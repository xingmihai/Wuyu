use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const LIBVPX_VERSION: &str = "1.16.0";
const LIBVPX_ARCHIVE_SHA256: &str =
    "7a479a3c66b9f5d5542a4c6a1b7d3768a983b1e5c14c60a9396edc9b649e015c";

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "android" {
        println!("cargo:rustc-link-lib=log");
        println!("cargo:rustc-link-lib=dl");
        println!("cargo:rustc-link-lib=unwind");
    }

    build_vpx_decoder(&target_os);

    let bindings = bindgen::Builder::default()
        .header("include/native_hook.h")
        .parse_callbacks(Box::new(bindgen::CargoCallbacks::new()))
        .generate()
        .expect("Failed to generate bindings");

    let out_path = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings
        .write_to_file(out_path.join("bindings.rs"))
        .expect("Failed to write bindings");
}

fn build_vpx_decoder(target_os: &str) {
    println!("cargo:rerun-if-changed=include/wekit_vpx_decoder.c");
    let include_paths = if target_os == "android" {
        vec![build_android_libvpx()]
    } else {
        pkg_config::Config::new()
            .cargo_metadata(false)
            .probe("vpx")
            .expect("libvpx development files are required for host builds")
            .include_paths
    };

    let mut wrapper = cc::Build::new();
    wrapper.file("include/wekit_vpx_decoder.c");
    include_paths.iter().for_each(|path| {
        wrapper.include(path);
    });
    wrapper.compile("wekit_vpx_decoder");

    if target_os == "android" {
        println!("cargo:rustc-link-lib=static=vpx");
        println!("cargo:rustc-link-lib=m");
    } else {
        println!("cargo:rustc-link-lib=vpx");
    }
}

fn build_android_libvpx() -> PathBuf {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is missing"));
    let archive = out_dir.join(format!("libvpx-{LIBVPX_VERSION}.tar.gz"));
    let source = out_dir.join(format!("libvpx-{LIBVPX_VERSION}"));
    let build = out_dir.join("libvpx-build");
    let library = build.join("libvpx.a");

    if !source.join("configure").is_file() {
        download_libvpx(&archive);
        let status = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive)
            .arg("-C")
            .arg(&out_dir)
            .status()
            .expect("failed to run tar while extracting libvpx");
        assert!(status.success(), "failed to extract libvpx");
    }

    if !library.is_file() {
        let _ = fs::remove_dir_all(&build);
        fs::create_dir_all(&build).expect("failed to create libvpx build directory");
        configure_android_libvpx(&source, &build);
        let jobs = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2)
            .min(8);
        let cc = target_tool("CC", &env::var("TARGET").expect("TARGET is missing"));
        let mut command = make_command(&cc);
        let status = command
            .arg(format!("-j{jobs}"))
            .current_dir(&build)
            .status()
            .expect("failed to run make while building libvpx");
        assert!(
            status.success() && library.is_file(),
            "failed to build libvpx"
        );
    }

    println!("cargo:rustc-link-search=native={}", build.display());
    source
}

fn download_libvpx(archive: &Path) {
    if archive.is_file() && file_sha256(archive) == LIBVPX_ARCHIVE_SHA256 {
        return;
    }
    let _ = fs::remove_file(archive);
    let url =
        format!("https://github.com/webmproject/libvpx/archive/refs/tags/v{LIBVPX_VERSION}.tar.gz");
    let status = Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error"])
        .arg(&url)
        .arg("--output")
        .arg(archive)
        .status()
        .expect("failed to run curl while downloading libvpx");
    assert!(status.success(), "failed to download libvpx");
    assert_eq!(
        file_sha256(archive),
        LIBVPX_ARCHIVE_SHA256,
        "libvpx archive checksum mismatch",
    );
}

fn configure_android_libvpx(source: &Path, build: &Path) {
    let rust_target = env::var("TARGET").expect("TARGET is missing");
    let vpx_target = match rust_target.as_str() {
        "aarch64-linux-android" => "arm64-android-gcc",
        "armv7-linux-androideabi" => "armv7-android-gcc",
        other => panic!("unsupported Android target for libvpx: {other}"),
    };
    let cc = target_tool("CC", &rust_target);
    let cxx = target_tool("CXX", &rust_target);
    let ar = target_tool("AR", &rust_target);
    let toolchain = cc
        .parent()
        .expect("Android compiler has no parent directory");
    let configure = source.join("configure");
    let mut command = if cfg!(windows) {
        let mut command = Command::new(find_git_bash());
        command.arg(shell_path(&configure));
        command
    } else {
        Command::new(&configure)
    };
    if cfg!(windows) {
        command.env("PATH", windows_libvpx_path(toolchain));
    }
    let status = command
        .arg(format!("--target={vpx_target}"))
        .args([
            "--disable-examples",
            "--disable-tools",
            "--disable-docs",
            "--disable-unit-tests",
            "--disable-install-bins",
            "--disable-install-docs",
            "--disable-webm-io",
            "--disable-libyuv",
            "--disable-vp8",
            "--disable-vp9-encoder",
            "--enable-vp9-decoder",
            "--enable-pic",
            "--enable-small",
        ])
        .env("CC", shell_tool(&cc))
        .env("CXX", shell_tool(&cxx))
        .env("LD", shell_tool(&cc))
        .env("AR", shell_tool(&ar))
        .env("AS", format!("{} -c", shell_tool(&cc)))
        .env("NM", shell_tool(&toolchain.join("llvm-nm")))
        .env("STRIP", shell_tool(&toolchain.join("llvm-strip")))
        .current_dir(build)
        .status()
        .expect("failed to configure libvpx");
    assert!(status.success(), "failed to configure libvpx");
}

fn shell_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn shell_tool(path: &Path) -> String {
    if cfg!(windows) {
        path.file_name()
            .expect("tool path has no file name")
            .to_string_lossy()
            .into_owned()
    } else {
        shell_path(path)
    }
}

fn find_git_bash() -> PathBuf {
    if let Some(path) = env::var_os("GIT_BASH") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return path;
        }
    }

    let output = Command::new("git")
        .arg("--exec-path")
        .output()
        .expect("Git is required to locate Git Bash on Windows");
    assert!(output.status.success(), "failed to locate Git Bash");
    let exec_path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let git_root = exec_path
        .ancestors()
        .nth(3)
        .expect("unexpected Git exec path layout");
    let bash = git_root.join("bin/bash.exe");
    assert!(bash.is_file(), "Git Bash not found at {}", bash.display());
    bash
}

fn make_command(cc: &Path) -> Command {
    if !cfg!(windows) {
        return Command::new(env::var_os("MAKE").unwrap_or_else(|| "make".into()));
    }

    let toolchain_dir = cc
        .parent()
        .expect("Android compiler has no parent directory");
    let host = toolchain_dir
        .parent()
        .and_then(Path::file_name)
        .expect("Android compiler has no NDK host directory");
    let ndk_root = toolchain_dir
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "toolchains"))
        .and_then(Path::parent)
        .expect("Android compiler is not inside an NDK toolchain");
    let make = env::var_os("MAKE")
        .map(PathBuf::from)
        .unwrap_or_else(|| ndk_root.join("prebuilt").join(host).join("bin/make.exe"));
    if make.components().count() > 1 {
        assert!(make.is_file(), "NDK Make not found at {}", make.display());
    }

    let bash = find_git_bash();
    let mut command = Command::new(make);
    command.env("SHELL", shell_path(&bash));
    command.env("PATH", windows_libvpx_path(toolchain_dir));
    command
}

fn windows_libvpx_path(toolchain_dir: &Path) -> std::ffi::OsString {
    let bash = find_git_bash();
    let git_root = bash
        .parent()
        .and_then(Path::parent)
        .expect("unexpected Git Bash path layout");
    let mut path = vec![
        toolchain_dir.to_path_buf(),
        git_root.join("usr/bin"),
        git_root.join("bin"),
    ];
    path.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
    env::join_paths(path).expect("failed to construct libvpx build PATH")
}

fn target_tool(prefix: &str, target: &str) -> PathBuf {
    let candidates = [
        format!("{prefix}_{target}"),
        format!("{prefix}_{}", target.replace('-', "_")),
        prefix.to_string(),
    ];
    candidates
        .iter()
        .find_map(env::var_os)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{prefix} is not configured for {target}"))
}

fn file_sha256(path: &Path) -> String {
    let bytes = fs::read(path).expect("failed to read downloaded libvpx archive");
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

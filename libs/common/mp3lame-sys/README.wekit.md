# WeKit patch

This is `mp3lame-sys` 0.1.11 from upstream commit
`a60ed555c6160505a6ca3ab1d5e3d2b336753d0d`.

The bundled `configMS.h` uses preprocessor macros for fixed-width integer types
when the build host is Windows and the compiler defines `__GNUC__`. Android NDK
Clang already provides those types through `<stdint.h>`, so the macros corrupt
the NDK header declarations. The local patch includes `<stdint.h>` instead.

Git for Windows records the vendored Autotools scripts without Unix executable
bits. The build script restores those bits before invoking Autotools so the
workspace patch also remains buildable on Linux and macOS.

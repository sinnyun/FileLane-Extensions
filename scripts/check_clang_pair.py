"""Early Windows native bindgen sanity check, before expensive Assimp/ANGLE builds."""
from __future__ import annotations

import ctypes as c
import os
import re
import subprocess
import tempfile
from pathlib import Path


class CXString(c.Structure):
    _fields_ = [("data", c.c_void_p), ("private_flags", c.c_uint)]


def main():
    clang = Path(os.environ["CLANG_PATH"])
    dll = Path(os.environ["LIBCLANG_PATH"]) / "libclang.dll"
    resource = subprocess.check_output([str(clang), "--print-resource-dir"], text=True).strip()
    version = subprocess.check_output([str(clang), "--version"], text=True)
    # Both executables must come from one installation, and their builtin
    # headers must exist so bindgen cannot discover VS's different Clang.
    assert clang.parent.resolve() == dll.parent.resolve()
    assert (Path(resource) / "include" / "mmintrin.h").is_file(), resource
    lib = c.CDLL(str(dll))
    lib.clang_getClangVersion.restype = CXString
    lib.clang_getCString.argtypes = [CXString]
    lib.clang_getCString.restype = c.c_char_p
    lib.clang_disposeString.argtypes = [CXString]

    def string(v):
        s = lib.clang_getCString(v).decode("utf-8", "replace")
        lib.clang_disposeString(v)
        return s

    libversion = string(lib.clang_getClangVersion())
    assert re.search(r"version (\d+)", libversion)[1] == re.search(r"version (\d+)", version)[1], (libversion, version)
    lib.clang_createIndex.argtypes = [c.c_int, c.c_int]
    lib.clang_createIndex.restype = c.c_void_p
    lib.clang_parseTranslationUnit.argtypes = [c.c_void_p, c.c_char_p, c.POINTER(c.c_char_p), c.c_int,
                                               c.c_void_p, c.c_uint, c.c_uint]
    lib.clang_parseTranslationUnit.restype = c.c_void_p
    lib.clang_getNumDiagnostics.argtypes = [c.c_void_p]
    lib.clang_getNumDiagnostics.restype = c.c_uint
    lib.clang_getDiagnostic.argtypes = [c.c_void_p, c.c_uint]
    lib.clang_getDiagnostic.restype = c.c_void_p
    lib.clang_getDiagnosticSeverity.argtypes = [c.c_void_p]
    lib.clang_getDiagnosticSeverity.restype = c.c_uint
    lib.clang_getDiagnosticSpelling.argtypes = [c.c_void_p]
    lib.clang_getDiagnosticSpelling.restype = CXString
    lib.clang_disposeDiagnostic.argtypes = [c.c_void_p]
    lib.clang_disposeTranslationUnit.argtypes = [c.c_void_p]
    lib.clang_disposeIndex.argtypes = [c.c_void_p]
    index = lib.clang_createIndex(0,0)
    tu = None
    try:
        with tempfile.TemporaryDirectory(prefix="filelane-clang-probe-") as d:
            path = Path(d) / "probe.cpp"
            path.write_text("#include <vector>\n#include <emmintrin.h>\n#include <mmintrin.h>\n"
                            "std::vector<int> check;\n", encoding="utf-8")
            args = [b"-x",b"c++",b"-std=c++17",b"--target=x86_64-pc-windows-msvc",
                    b"-resource-dir",resource.encode("utf-8")]
            # Same Clang driver and libclang resource dir as bindgen below.
            proc = subprocess.run([str(clang), "-fsyntax-only", *[a.decode() for a in args], str(path)],
                                  check=True, capture_output=True, text=True)
            tu = lib.clang_parseTranslationUnit(index, str(path).encode("utf-8"),
                                              (c.c_char_p*len(args))(*args),len(args),None,0,0)
            assert tu, "libclang failed to create translation unit"
            errors = []
            for i in range(lib.clang_getNumDiagnostics(tu)):
                diag = lib.clang_getDiagnostic(tu,i)
                if lib.clang_getDiagnosticSeverity(diag)>=3:
                    errors.append(string(lib.clang_getDiagnosticSpelling(diag)))
                lib.clang_disposeDiagnostic(diag)
            assert not errors, errors
            print("Native Clang/libclang/headers/MSVC sanity check passed:", libversion, resource)
    finally:
        if tu: lib.clang_disposeTranslationUnit(tu)
        lib.clang_disposeIndex(index)


if __name__=="__main__":
    main()

This is no version of Wrensmith. To get the app, look at <https://wrensmith.eu>.

It is one file that the app for Windows brings along: `dxcompiler.dll`, the [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler). We build it from its open source code, so that the first picture of a scene comes in a few seconds. It is not the file that Microsoft gives out, and Microsoft did not check it. We changed no line of the source, and gave the file our own name and version.

`licences.txt` has the licences of its makers.

You can check that a workflow of this repository built it, from [this commit](https://github.com/Vernum-Projecten/wrensmith/commit/@COMMIT@) of `main`:

```sh
gh attestation verify dxcompiler.dll -R Vernum-Projecten/wrensmith \
  --signer-workflow Vernum-Projecten/wrensmith/.github/workflows/directx-compiler-build.yml \
  --source-ref refs/tags/@TAG@ --source-digest @COMMIT@
```

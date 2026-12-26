# Third-Party Notices

OpenShell includes code derived from the PowerShell project
(https://github.com/PowerShell/PowerShell), used under the MIT license.
Per the reuse policy documented in `docs/ps-ref-reuse-audit.md`, derived
files retain their original copyright headers.

## PowerShell (MIT License)

- `src/OpenShell.Core/Parsing/CharTraits.cs` — ported from the PowerShell
  tokenizer character-trait tables.

MIT License

Copyright (c) Microsoft Corporation.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## SkiaSharp

The .NET preview service uses [SkiaSharp](https://github.com/mono/SkiaSharp)
(MIT) and its platform-specific native assets. See the accompanying
[Skia notices](https://skia.googlesource.com/skia/+/main/LICENSE) and package
licenses for bundled third-party code.

## Windows x64 desktop

The native desktop uses [GPUI Liquid Glass](https://github.com/tylevnovik/gpui-liquid-glass/tree/4c9e81a7bb391a36c606c1989d97b6154fb0593a)
and its modified gpui_renderer_d3d11 0.3.0 under Apache-2.0.
Copyright 2026 GPUI Liquid Glass contributors.
Renderer copyright 2022–2025 Zed Industries, Inc.
The pinned renderer revision is the same as the component revision.
The interface also uses GPUI Kit, Lucide and Feather icons.
The application logo and background are OpenShell SVG assets.

The Windows x64 portable bundle includes the upstream LICENSE, NOTICE,
renderer notes, Lucide and Feather licenses, Rust library notices,
dependency inventory and license texts in the licenses directory.
The upstream NOTICE also describes optional examples and WebView2.
OpenShell does not ship the playground, those example illustrations
or WebView2. The option-ext source archive is the unmodified Cargo
package verified against Cargo.lock.

## NuGet dependencies

Runtime dependencies (SSH.NET, BouncyCastle.Cryptography, Avalonia,
ReactiveUI, Serilog, OpenTelemetry, Tomlyn, Microsoft.Data.Sqlite,
SkiaSharp, and Microsoft.Extensions.*) are distributed under
their respective licenses; see each package's license metadata on nuget.org.

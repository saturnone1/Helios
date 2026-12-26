#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
# Build the desktop operator with the Windows .NET Framework WPF runtime.
set -eu
out=${1:?supply the output directory}
framework=/c/Windows/Microsoft.NET/Framework64/v4.0.30319
refs=()
for lib in PresentationFramework PresentationCore WindowsBase; do
  refs+=("-r:$(cygpath -w "$framework/WPF/$lib.dll")")
done
"$framework/csc.exe" -nologo -target:winexe -optimize+ "${refs[@]}" -r:System.Xaml.dll -r:System.Web.Extensions.dll -r:Microsoft.CSharp.dll "-out:$(cygpath -w "$out/Sunshine-Operator.exe")" SunshineOperator.cs

# Grava no plugin o SHA-256 do módulo compilado. O Sunbird só carrega o arquivo que tiver esse hash.
$ErrorActionPreference = 'Stop'
$dll = Join-Path $PSScriptRoot '..\vdoshare_nativo.dll'; $js = Join-Path $PSScriptRoot '..\vdoshare.js'
$h = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($dll))).Replace('-', '').ToLower()
$padrao = 'const LIB_SHA256 = "[^"]*"'; $t = [IO.File]::ReadAllText($js)
if ([regex]::Matches($t, $padrao).Count -ne 1) { throw 'Não achei a linha LIB_SHA256 em vdoshare.js; nada foi alterado.' }
[IO.File]::WriteAllText($js, [regex]::Replace($t, $padrao, "const LIB_SHA256 = `"$h`""), (New-Object Text.UTF8Encoding $false))
"módulo: $h"

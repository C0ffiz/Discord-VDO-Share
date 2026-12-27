@echo off
chcp 65001 >nul
powershell -NoProfile -ExecutionPolicy Bypass -Command "$raiz='%~dp0'; iex ((Get-Content -LiteralPath '%~f0' -Raw -Encoding UTF8) -replace '(?s)^.*?\r?\n#PS\r?\n','')"
if "%~1"=="" pause
exit /b
#PS
# Instala (ou reinstala) o VDOShare no Sunbird sem internet: copia o plugin e o módulo nativo para a pasta dele.
$ErrorActionPreference = 'Stop'
try {
    $lista = Join-Path $env:LOCALAPPDATA 'Sunbird\discord.txt'
    if (-not (Test-Path $lista)) { throw 'O Sunbird não está instalado. Baixe em https://sunbird.tools, abra o Discord por ele uma vez e rode de novo.' }
    $app = [IO.File]::ReadAllText($lista).Trim()
    # Cópia própria do Phoenix: os dados ficam ao lado de "app". Instalação oficial do Discord: em <canal>\phoenix ou <canal>-PhoenixData.
    $dados = if ((Split-Path $app -Leaf) -eq 'app') { Split-Path $app } elseif (Test-Path "$app-PhoenixData") { "$app-PhoenixData" } else { Join-Path $app 'phoenix' }
    $casa = Join-Path $dados 'sunbird'; $dll = Join-Path $raiz 'vdoshare_nativo.dll'; $js = Join-Path $raiz 'vdoshare.js'
    $h = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($dll))).Replace('-', '').ToLower()
    if (-not [IO.File]::ReadAllText($js).Contains("LIB_SHA256 = `"$h`"")) { throw 'O plugin e o módulo não são da mesma versão. Baixe a pasta de novo.' }
    New-Item -ItemType Directory -Force "$casa\native", "$casa\plugins" | Out-Null
    Copy-Item $dll "$casa\native\$h.dll" -Force; Copy-Item $js "$casa\plugins\vdoshare.js" -Force
    Write-Host "  VDOShare instalado em $casa"
    Write-Host '  Feche o Discord de vez (ícone ao lado do relógio) e abra de novo pelo Sunbird. Quando ele perguntar, clique em "Allow Native Code".'
} catch { Write-Host "  Não foi possível: $($_.Exception.Message)" }

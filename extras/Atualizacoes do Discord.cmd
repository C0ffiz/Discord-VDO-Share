@echo off
chcp 65001 >nul
powershell -NoProfile -ExecutionPolicy Bypass -Command "$a='%~1'; iex ((Get-Content -LiteralPath '%~f0' -Raw -Encoding UTF8) -replace '(?s)^.*?\r?\n#PS\r?\n','')"
exit /b
#PS
# Trava ou libera as atualizações dos dois Discords. Uso: duplo clique, ou com o argumento travar | liberar | estado.
$ErrorActionPreference = 'Stop'; $utf8 = New-Object Text.UTF8Encoding $false
$dados = Join-Path $env:APPDATA 'discordcanary'; $raiz = Join-Path $env:LOCALAPPDATA 'DiscordCanary'; $cfg = Join-Path $dados 'settings.json'
$sunbird = Join-Path $env:LOCALAPPDATA 'DiscordPhoenix\sunbird\launcher.conf'
$fixos = @(@{ N = 'phoenix'; F = 'pinned_phoenix_update.json'; K = 'USE_PINNED_PHOENIX_UPDATE_MANIFEST' }, @{ N = 'app'; F = 'pinned_update.json'; K = 'USE_PINNED_UPDATE_MANIFEST' })
Add-Type -Namespace Win -Name Sqlite -MemberDefinition @'
[DllImport("winsqlite3.dll", CharSet = CharSet.Ansi)] static extern int sqlite3_open_v2(byte[] f, out IntPtr db, int flags, IntPtr v);
[DllImport("winsqlite3.dll")] static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int n, out IntPtr st, IntPtr t);
[DllImport("winsqlite3.dll")] static extern int sqlite3_step(IntPtr st); [DllImport("winsqlite3.dll")] static extern IntPtr sqlite3_column_blob(IntPtr st, int c); [DllImport("winsqlite3.dll")] static extern int sqlite3_column_bytes(IntPtr st, int c);
[DllImport("winsqlite3.dll")] static extern int sqlite3_finalize(IntPtr st); [DllImport("winsqlite3.dll")] static extern int sqlite3_close(IntPtr db);
public static string Read(string file, string key) { IntPtr db, st; var u = System.Text.Encoding.UTF8; string r = null;
  if (sqlite3_open_v2(u.GetBytes(file + "\0"), out db, 1, IntPtr.Zero) != 0) { sqlite3_close(db); return null; }
  if (sqlite3_prepare_v2(db, u.GetBytes("SELECT value FROM key_values WHERE key='" + key.Replace("'", "''") + "'\0"), -1, out st, IntPtr.Zero) == 0) { if (sqlite3_step(st) == 100) { var b = new byte[sqlite3_column_bytes(st, 0)]; Marshal.Copy(sqlite3_column_blob(st, 0), b, 0, b.Length); r = u.GetString(b); } sqlite3_finalize(st); }
  sqlite3_close(db); return r; }
'@
function Ver($v) { $v -join '.' }
function Ligar($ligado) {
    $s = [IO.File]::ReadAllText($cfg) | ConvertFrom-Json
    foreach ($x in $fixos) { $s | Add-Member -NotePropertyName $x.K -NotePropertyValue $ligado -Force }
    [IO.File]::WriteAllText("$cfg.novo", ($s | ConvertTo-Json -Depth 20), $utf8); Move-Item -LiteralPath "$cfg.novo" $cfg -Force
}
function Sunbird-Auto($ligado) { if (Test-Path $sunbird) { $t = [IO.File]::ReadAllText($sunbird); foreach ($k in 'auto_update', 'update_themes') { $t = $t -replace "(?m)^$k=\w+", "$k=$($ligado.ToString().ToLower())" }; [IO.File]::WriteAllText($sunbird, $t, $utf8) } }
function Travar {
    $db = Join-Path $raiz 'installer.db'; $pinos = @{}
    foreach ($x in $fixos) {
        $h = [Win.Sqlite]::Read($db, "host/$($x.N)/canary/win/x64"); $m = [Win.Sqlite]::Read($db, "latest/host/$($x.N)/canary/win/x64")
        if (-not $h -or -not $m) { throw "Não encontrei o registro da instalação ($($x.N))." }
        $hosts = @($h | ConvertFrom-Json | ForEach-Object { $_ }); $alvo = Ver ($m | ConvertFrom-Json).full.host_version
        if ($hosts | Where-Object install_state -eq 'PendingInstall') { throw 'Há uma atualização pela metade. Abra o Discord Canary, espere um minuto, feche-o e tente de novo.' }
        if (-not ($hosts | Where-Object { $_.install_state -eq 'Installed' -and (Ver $_.host_version.version) -eq $alvo })) { throw "A versão registrada ($alvo) não é a instalada. Abra o Discord Canary, espere um minuto e tente de novo." }
        $pinos[$x.F] = $m; Write-Host "  Canary ($($x.N)): fixado em $alvo"
    }
    foreach ($f in $pinos.Keys) { [IO.File]::WriteAllText((Join-Path $dados $f), $pinos[$f], $utf8) }
    Ligar $true; Sunbird-Auto $false; Write-Host '  Atualizações travadas. Valem a partir da próxima abertura de cada um.'
}
function Liberar { Ligar $false; Write-Host '  Canary liberado: ele se atualiza na próxima abertura. Depois rode "travar" de novo.'; Write-Host '  Principal: atualize por dentro dele, em Configurações > Sunbird > Updater. Ele não se atualiza sozinho.' }
function Estado {
    $s = [IO.File]::ReadAllText($cfg) | ConvertFrom-Json
    foreach ($x in $fixos) { $p = Join-Path $dados $x.F; $ok = $s.($x.K) -eq $true -and (Test-Path $p); Write-Host ("  Canary ({0}): {1}" -f $x.N, $(if ($ok) { "TRAVADO em $(Ver ([IO.File]::ReadAllText($p) | ConvertFrom-Json).full.host_version)" } else { 'atualiza sozinho' })) }
    $c = if (Test-Path $sunbird) { [IO.File]::ReadAllText($sunbird) } else { '' }
    Write-Host ("  Principal (Sunbird, plugins e Discord): {0}" -f $(if ($c -match '(?m)^auto_update=false') { 'TRAVADO' } else { 'atualiza sozinho' }))
}
try {
    switch ($a) { 'travar' { Travar } 'liberar' { Liberar } 'estado' { Estado }
        default { while ($true) { Write-Host "`n=== Atualizações do Discord ==="; Estado; Write-Host "`n 1) Travar na versão atual`n 2) Permitir atualizar o Canary`n 0) Sair"; switch ("$(Read-Host 'Opção')") { '1' { Travar } '2' { Liberar } '0' { return } '' { return } } } } }
} catch { Write-Host "  Não foi possível: $($_.Exception.Message)"; exit 1 }

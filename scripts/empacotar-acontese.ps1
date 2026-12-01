# Monta o pacote de uma versão do AconteseNvidia: AconteseNvidia.exe + engine\victory.exe num zip, e assinatura
# opcional (.zip.sig) feita com a chave privada. A chave privada nunca vai para o repositório.
#
# Uso (depois de `cargo build --release -p victory -p acontese`):
#   powershell -ExecutionPolicy Bypass -File scripts\empacotar-acontese.ps1 [-Chave <acontese-chave-privada.bin>]
# Saem dist\AconteseNvidia-v<versão>.zip (e .zip.sig quando `-Chave` é informada).
param(
    [string]$Chave = '',
    [string]$Launcher = 'target\release\AconteseNvidia.exe',
    [string]$Motor = 'target\release\victory.exe',
    [string]$Saida = 'dist',
    [string]$Versao = ''
)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot

if (-not $Versao) {
    $linha = Select-String -Path (Join-Path $raiz 'apps\acontese\Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $linha) { throw 'não achei a versão em apps\acontese\Cargo.toml' }
    $Versao = $linha.Matches[0].Groups[1].Value
}
foreach ($arquivo in @($Launcher, $Motor)) {
    if (-not (Test-Path -LiteralPath $arquivo)) { throw "não achei $arquivo" }
}
if ($Chave -and -not (Test-Path -LiteralPath $Chave)) { throw "não achei $Chave" }
$Launcher = (Resolve-Path -LiteralPath $Launcher).Path
$Motor = (Resolve-Path -LiteralPath $Motor).Path
if ($Chave) { $Chave = (Resolve-Path -LiteralPath $Chave).Path }

New-Item -ItemType Directory -Force $Saida | Out-Null
$Saida = (Resolve-Path -LiteralPath $Saida).Path
$zip = Join-Path $Saida "AconteseNvidia-v$Versao.zip"
$sig = "$zip.sig"
foreach ($velho in @($zip, $sig, "$sig.erro.txt")) { if (Test-Path -LiteralPath $velho) { Remove-Item -LiteralPath $velho } }

# O conteúdo do zip, com os nomes no padrão do zip (barra normal; o Compress-Archive do PowerShell 5.1 grava "\"):
# o launcher na raiz, o motor em engine/ e um LEIA-ME.txt.
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
# O repositório das Releases é o mesmo que o launcher usa (REPO em apps/acontese/src/atualizar.rs).
$Repo = ''
$fonte = Join-Path $PSScriptRoot '..\apps\acontese\src\atualizar.rs'
if (Test-Path -LiteralPath $fonte) {
    $m = Select-String -LiteralPath $fonte -Pattern 'pub const REPO: &str = "([^"]*)";' | Select-Object -First 1
    if ($m) { $Repo = $m.Matches[0].Groups[1].Value }
}
$codigo = if ($Repo) {
    "Código aberto (GPL): o código desta versão fica em https://github.com/$Repo/tree/v$Versao`r`ne no `"Source code`" da Release. As próximas versões chegam pelo botão ATUALIZAR."
} else { '' }
$leiame = @"
AconteseNvidia v$Versao
$(if ($Repo) { "https://github.com/$Repo" })

1. Extraia TUDO deste zip numa pasta sua, que pode ser a do jogo (botão direito no zip >
   Extrair Tudo). Ficam:
     AconteseNvidia.exe       o launcher
     engine\victory.exe       o motor (fica nesta pasta engine, ao lado do launcher)
2. Abra o AconteseNvidia.exe e vá em INSTALAÇÃO: escolha a pasta do seu jogo (se o launcher
   estiver dentro dela, ele acha sozinho), baixe os arquivos da NVIDIA e prepare os shaders.
3. INÍCIO > JOGAR. Com o jogo aberto, o launcher fecha sozinho.

Tudo fica nesta pasta: a configuração (AconteseNvidia.toml) e, em acontese\, os saves e logs,
o cache de shaders, os arquivos da NVIDIA e as configurações do F1. A pasta é portátil: pode
mover ou copiar. Na INSTALAÇÃO dá para escolher outra pasta para cada coisa.

Para testar um motor próprio compilado do código-fonte, em INSTALAÇÃO > MOTOR > ESCOLHER PASTA,
aponte para a pasta do seu victory.exe.
$codigo

Requisitos: Windows 11 ou Windows 10 (64 bits, 1909+; EXPERIMENTAL, ainda não testado), GPU NVIDIA RTX e a sua cópia do jogo (Xbox Series, versão 1.0.2.1).
Nada do jogo vem neste pacote.
"@ -replace "`r?`n", "`r`n"
$arquivo = [System.IO.Compression.ZipFile]::Open($zip, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    $nivel = [System.IO.Compression.CompressionLevel]::Optimal
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($arquivo, $Launcher, 'AconteseNvidia.exe', $nivel)
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($arquivo, $Motor, 'engine/victory.exe', $nivel)
    $escritor = New-Object System.IO.StreamWriter(($arquivo.CreateEntry('LEIA-ME.txt', $nivel).Open()), (New-Object System.Text.UTF8Encoding($true)))
    $escritor.Write($leiame)
    $escritor.Dispose()
} finally {
    $arquivo.Dispose()
}

if ($Chave) {
    # A assinatura, pelo próprio launcher (CNG do Windows, ECDSA P-256 sobre o SHA-256 do zip).
    $p = Start-Process -FilePath $Launcher -ArgumentList @('--assinar', "`"$zip`"", "`"$Chave`"") -Wait -PassThru
    if ($p.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $sig)) {
        $erro = if (Test-Path -LiteralPath "$sig.erro.txt") { Get-Content -Raw -LiteralPath "$sig.erro.txt" } else { "código $($p.ExitCode)" }
        throw "a assinatura falhou: $erro"
    }
    $p = Start-Process -FilePath $Launcher -ArgumentList @('--conferir', "`"$zip`"") -Wait -PassThru
    if ($p.ExitCode -ne 0) {
        $erro = if (Test-Path -LiteralPath "$sig.erro.txt") { Get-Content -Raw -LiteralPath "$sig.erro.txt" } else { "código $($p.ExitCode)" }
        Remove-Item -LiteralPath $sig
        throw "a assinatura não confere com a chave pública do launcher: $erro"
    }
}

$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash
''
"Pacote da versão $Versao pronto:"
"  $zip ($([math]::Round((Get-Item -LiteralPath $zip).Length / 1MB, 1)) MB, SHA-256 $hash)"
if ($Chave) { "  $sig (conferida com a chave pública do launcher)" }

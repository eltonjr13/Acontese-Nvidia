# Gera apps\acontese\assets\acontese.ico: a marca original do AconteseNvidia ("AN" num quadrado com o degradê rosa e
# laranja do launcher), em 16 a 256 pixels, cada tamanho em PNG dentro do .ico. É o ícone do .exe. O logo do jogo nunca
# vai no exe nem no repositório: o launcher usa o da cópia do usuário, em tempo de execução (src\icone.rs).
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$raiz = Split-Path -Parent $PSScriptRoot
$destino = Join-Path $raiz 'apps\acontese\assets\acontese.ico'
New-Item -ItemType Directory -Force (Split-Path $destino) | Out-Null

function Desenhar([int]$lado) {
    $bmp = New-Object System.Drawing.Bitmap $lado, $lado, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.Clear([System.Drawing.Color]::Transparent)
    # Quadrado de cantos redondos com o degradê do botão JOGAR.
    $m = [Math]::Max(1, [int]($lado * 0.04)); $l = $lado - 2 * $m; $r = [Math]::Max(2, [int]($l * 0.22))
    $caminho = New-Object System.Drawing.Drawing2D.GraphicsPath
    $caminho.AddArc($m, $m, 2 * $r, 2 * $r, 180, 90)
    $caminho.AddArc($m + $l - 2 * $r, $m, 2 * $r, 2 * $r, 270, 90)
    $caminho.AddArc($m + $l - 2 * $r, $m + $l - 2 * $r, 2 * $r, 2 * $r, 0, 90)
    $caminho.AddArc($m, $m + $l - 2 * $r, 2 * $r, 2 * $r, 90, 90)
    $caminho.CloseFigure()
    $rosa = [System.Drawing.Color]::FromArgb(255, 0xFF, 0x3F, 0x8E); $laranja = [System.Drawing.Color]::FromArgb(255, 0xFF, 0x9A, 0x3C)
    $pincel = New-Object System.Drawing.Drawing2D.LinearGradientBrush (New-Object System.Drawing.Point 0, 0), (New-Object System.Drawing.Point $lado, $lado), $rosa, $laranja
    $g.FillPath($pincel, $caminho)
    # "AN" em branco (Bahnschrift, que vem no Windows 10 e 11; senão a do sistema).
    $familia = if ((New-Object System.Drawing.Text.InstalledFontCollection).Families.Name -contains 'Bahnschrift') { 'Bahnschrift' } else { 'Segoe UI' }
    $fonte = New-Object System.Drawing.Font $familia, ([float]($lado * 0.42)), ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
    $formato = New-Object System.Drawing.StringFormat
    $formato.Alignment = [System.Drawing.StringAlignment]::Center; $formato.LineAlignment = [System.Drawing.StringAlignment]::Center
    $area = New-Object System.Drawing.RectangleF 0, ([float]($lado * 0.03)), $lado, $lado
    $g.DrawString('AN', $fonte, [System.Drawing.Brushes]::White, $area, $formato)
    $g.Dispose()
    $fluxo = New-Object System.IO.MemoryStream
    $bmp.Save($fluxo, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    return ,$fluxo.ToArray()
}

$tamanhos = 256, 64, 48, 40, 32, 24, 20, 16
$imagens = foreach ($t in $tamanhos) { ,(Desenhar $t) }
# O .ico: cabeçalho, uma entrada de 16 bytes por tamanho e os PNGs.
$saida = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $saida
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$tamanhos.Count)
$deslocamento = 6 + 16 * $tamanhos.Count
for ($i = 0; $i -lt $tamanhos.Count; $i++) {
    $t = $tamanhos[$i]; $dados = $imagens[$i]
    $b = if ($t -ge 256) { 0 } else { $t }
    $w.Write([byte]$b); $w.Write([byte]$b); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$dados.Length); $w.Write([uint32]$deslocamento)
    $deslocamento += $dados.Length
}
foreach ($dados in $imagens) { $w.Write($dados) }
$w.Flush()
[IO.File]::WriteAllBytes($destino, $saida.ToArray())
"ícone: $destino ($($saida.Length) bytes, $($tamanhos.Count) tamanhos)"

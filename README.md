# AconteseNvidia

Plataforma de execução, otimização de CPU/memória e interface nativa para **Grand Theft Auto VI (Xbox Series, 1.0.2.1)** no Windows sobre a camada de compatibilidade **VIctory**, com foco contínuo em **30 FPS nativos sem Frame Generation** e uso acessível via launcher nativo.

> Documentação técnica detalhada (arquitetura do launcher, otimizações implementadas, engenharia reversa conceitual do `game_scarlett_master.exe` e plano para 30 FPS travados de dia e de noite): veja [docs/otimizacoes-e-arquitetura.md](docs/otimizacoes-e-arquitetura.md).
> **Política de conteúdo:** nenhum arquivo do jogo é distribuído neste repositório ([docs/asset-policy.md](docs/asset-policy.md)).

---

## Como jogar

1. Baixe o `AconteseNvidia-vX.Y.Z.zip` mais recente em **[Releases](../../releases)** e extraia **sem arrastar arquivos para fora do zip** (o Explorador apaga o que for arrastado). O zip traz só o `AconteseNvidia.exe` e o `engine\victory.exe`.
2. Coloque os dois na pasta da **sua cópia** do jogo (Xbox Series, versão 1.0.2.1) ou aponte a pasta pelo botão ESCOLHER.
3. Abra o `AconteseNvidia.exe`: ele baixa o que falta direto das fontes oficiais (NVIDIA Streamline/DLSS e, no Windows 10, o DirectX 12 Agility SDK da Microsoft), conferindo as assinaturas digitais.
4. Na primeira vez, deixe o **preparo dos shaders** terminar (alguns minutos; só se repete quando o tradutor muda). Depois é só **JOGAR**.

As atualizações chegam pelo botão ATUALIZAR do launcher. Cada pacote é assinado (ECDSA P-256) e o launcher recusa pacote sem assinatura válida.

### Requisitos

| | |
|---|---|
| Sistema | **Windows 11** (testado). **Windows 10 1909+ é experimental**: o suporte pelo Agility SDK está implementado, mas ainda não foi testado num PC com Windows 10 — relatos são bem-vindos nas Issues |
| GPU | Placa com DirectX 12 e Shader Model 6.6. Referência: NVIDIA RTX (DLSS e geração de quadros exigem RTX) |
| Memória | 32 GB de RAM e 12–16 GB de VRAM recomendados; 16 GB de RAM / 8 GB de VRAM ainda estão em ajuste |
| Jogo | A sua cópia do jogo. **Nenhum arquivo do jogo é distribuído aqui** |

---

## 1. Visão geral e estrutura do repositório

| Caminho | Responsabilidade |
|---|---|
| `apps/acontese` | Launcher nativo Win32/GDI em Rust (`AconteseNvidia.exe`): instalação guiada, DLSS/Agility SDK, preparo de shaders, configuração sincronizada e execução |
| `apps/victory` | Motor e CLI (`victory.exe`): `play`, `run`, `preload`, `translate`, `warm`, `census`, `replay`, `get-d3d12` |
| `crates/victory-gpu` | Tradução D3D12.X → D3D12, escalonamento multi-thread, `write watch`, residência VRAM/RAM, menu F1, painel F3 e limitador F2 |
| `crates/victory-shader` | Tradutor/recompilador RDNA2 (wave64/wave32) → DXIL para placas PC |
| `crates/victory-hle` | Implementação das APIs de sistema do console (memória `xmem`, `gameinput`, `dstorage`, áudio, UI) |
| `crates/victory-loader` | Preparo e carregamento nativo x86-64 do executável do título, redirecionamento de TLS e hooks |
| `crates/victory-core` | Configuração, logging estruturado e guarda contra gravação dentro do repositório |
| `crates/victory-pipeline`, `victory-formats`, `victory-pe`, `victory-game` | Cache endereçado por conteúdo, codecs BCPack/XMA, parsing PE e identidades do título |
| `scripts/` | Scripts PowerShell/CMD de build, benchmark automatizado e empacotamento |

---

## 2. Como o launcher (`apps/acontese`) funciona

O launcher foi construído do zero em Rust puro sobre **Win32 + GDI + `windows-sys`**, sem runtime assíncrono (`tokio`) e sem WebView, gerando um executável portátil único (`~1,3 MB`):

- **Desenho e entrada (`ui/mod.rs`, `ui/gfx.rs`, `ui/telas.rs`):** canvas RGBA em CPU via Win32 GDI com suporte completo a mouse, teclado e controle de Xbox (direcional, A/B, LB/RB). A arte de fundo é carregada dinamicamente da pasta da cópia do jogo do usuário (`icone.rs`).
- **Estrutura portátil (`config.rs`, `mover.rs`):** centraliza caminhos em `AconteseNvidia.toml` e organiza `acontese\config\acontese.txt`, `acontese\cache\`, `acontese\dados\` (saves e logs) e `acontese\nvidia\`, mantendo paridade total com o **menu F1 em português** dentro do jogo.
- **Dependências oficiais (`nvidia.rs`, `install.rs`, `net.rs`):** baixa os binários oficiais do **NVIDIA Streamline / DLSS** (`~35 MB`) conferindo assinatura digital, e no **Windows 10** instala automaticamente o **DirectX 12 Agility SDK** oficial (`D3D12Core.dll`), evitando conflitos com camadas de debug e falhas de inicialização.
- **Preparo de shaders e execução (`launch.rs`):** executa `victory preload` com barra de progresso estimando tempo restante e dispara `victory play` com perfis ajustados ao hardware (escalonando `VICTORY_THIN_THREADS`, `VIEW`, `UNDER` e `LAND` pelos núcleos lógicos do PC, além de suportar simulação controlada de orçamento via `VICTORY_SIM_VRAM_MB` / `VICTORY_SIM_RAM_MB`).
- **Teclado e Mouse nativos:** ao selecionar *Teclado e Mouse*, a interface do jogo passa a exibir glifos vetoriais de teclado e mouse no lugar dos ícones de controle.

---

## 3. Progresso de desempenho e meta de 30 FPS nativos

### Marcos concluídos (V15 – V17)
- **Thread de envio, fila e `write watch` (`host.rs`, `shadow.rs`, `watch.rs`, `texture.rs`):**
  - Varredura de texturas incremental por cursor com orçamento (`VICTORY_SWEEP_CURSOR`), refresh rápido (`VICTORY_REFRESH_FAST`) e redução da frequência de hash (`VICTORY_TEX_HASH_EVERY`).
  - Loteamento de `GetWriteWatch`, remoção de remapeamentos redundantes em segmentos ativos e reciclagem/prelúdio de listas fora da thread crítica (`VICTORY_LAND_ASIDE`, `VICTORY_PRELUDE_AHEAD`, `VICTORY_LIST_CLOSED_POOL`, `VICTORY_OFF_LINE`, `VICTORY_SNAP_BESIDE`, `VICTORY_DUE_INDEX`, `VICTORY_PLACED_FILLS`, `VICTORY_RYZEN_PREP`, `VICTORY_WRITES_FAST`, `VICTORY_TEXBACK_SAME`, `VICTORY_SUBMIT_SPLIT`, `VICTORY_ASK_FIRST`, `VICTORY_WC_BAR`).
  - Resultado direto na CPU de envio: custo acumulado das threads de guarda reduzido em **−89%** (`~24 ms → 2,56 ms`).
- **Controle de VRAM na cidade aberta (`resource.rs`, `descriptor/host.rs`, `library.rs`):**
  - Corrigida a lógica de evicção em `let_go_idle` (antes bloqueada sob pressão combinada de RAM no host) e habilitado descarte seguro de texturas não amostradas (`VICTORY_SAMPLED_EVICT=1`, `VICTORY_WINDOWS_BAR_MB=4096`, `VICTORY_CARD_WINDOWS_MB=0`, `VICTORY_TEXTURE_ROOM_PERCENT=70`, `VICTORY_TEXTURE_SOFT_MB=5120`, `VICTORY_LIBRARY_KEEP_MB=0`), eliminando o crescimento monotônico de VRAM na exploração da cidade.
- **Estabilidade do cache de shaders (`lock_closure.rs`):**
  - A chave do tradutor agora hasheia apenas o fecho de dependências do `victory-shader` no `Cargo.lock`, evitando invalidações desnecessárias do cache do usuário ao evoluir o launcher ou a camada de GPU.

### Medições de referência (v1.0)
Hardware de referência: RTX 4080 SUPER 16 GB, CPU 24 threads, 32 GB RAM — **Xbox Series S, 540p → 1080p DLSS Desempenho, Frame Generation OFF, Ray Tracing intacto**:

| Cenário | FPS mediano (`p50`) | Mín / Máx | Ritmo (`p95`) | Quadros `≤ 33,3 ms` | GPU | VRAM | RAM comprometida |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Dia (cidade, 150 s contínuos)** | **32,5 FPS** (`30,8 ms`) | 19,2 – 40,1 FPS | **26,0 FPS** (`38,4 ms`) | **74%** (100/135) | ~69% (`20,0 ms`) | 9,9 / 15,3 GB | 24,1 GB |
| **Noite (iluminação densa)** | **12,1 FPS** (`82,4 ms`) | 6 – 12 FPS | **9,1 FPS** (`109,9 ms`) | **0%** | 96–100% (`82,9 ms`) | 10,7–11,2 / 15,3 GB | ~22–24,5 GB |

---

## 4. Engenharia reversa do `game_scarlett_master.exe` (resumo conceitual)

Os estudos estáticos do executável do título (1.0.2.1) e o cruzamento com telemetria em runtime isolaram os seguintes mecanismos prioritários (documentados sem expor endereços ou dados do binário em [docs/otimizacoes-e-arquitetura.md](docs/otimizacoes-e-arquitetura.md)):

- **Classificação real de memória CPU × GPU:** grande parte das alocações marcadas apenas com proteção básica de leitura/escrita são de uso exclusivo de CPU ou regiões GPU-RW não coerentes; separá-las da sombra geral reduz drasticamente `write watch` e copy-backs desnecessários.
- **Commit de heaps no boot:** vários heaps de título reservam e commitam blocos inteiros de páginas grandes antecipadamente, embora parte relevante permaneça ociosa na prática.
- **Sufixos de tunables S × X e BVH:** o jogo resolve parâmetros de qualidade/memória por sufixos específicos de cada console (Series S vs Series X) e ajusta orçamentos internos de BVH de Ray Tracing por modo de vídeo.
- **Sincronização multi-fila e RT residual:** o título opera com 1 fila Direct, 4 filas Compute assíncronas e 1 fila Copy ligadas por barreiras entre filas, e inicializa o construtor de BVH mesmo quando o Ray Tracing está desligado na camada de tradução.

---

## 5. Próximas prioridades rumo aos 30 FPS nativos travados

1. **Corrigir o gargalo noturno (6–12 FPS):** em medições com `VICTORY_CARD_METER_PIPELINES=1`, apenas **dois compute shaders do atlas de iluminação de partículas** consomem **~51,45 ms/quadro** (~65% de todo o tempo de GPU à noite, vs `0,55 ms` do 3º pipeline mais pesado). Atacar a causa dessa explosão na tradução DXIL / execução wave32 é a prioridade nº 1.
2. **Elevar o `p95` diurno de 26 FPS para 30+ FPS constantes:** atuar em cima dos achados de RE (filtragem de sombra para páginas CPU-only, redução de reenvios de texturas indexadas e gargalos residuais de envio/streaming sem FG).
3. **Ajuste para PCs de 8 GB VRAM / 16 GB RAM:** usar o modo de simulação (`VICTORY_SIM_VRAM_MB`, `VICTORY_SIM_RAM_MB`) para calibrar o orçamento automático sem estourar memória compartilhada nem depender de swap pesado.

---

## 6. Compilação, testes e validação

Com a toolchain definida em `rust-toolchain.toml` e MSVC Build Tools:

```bash
cargo build --release -p victory -p acontese
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo xtask policy
```

> **Nota para desenvolvimento contínuo:** evite alterar `Cargo.toml`, `Cargo.lock` ou `crates/victory-shader` sem necessidade para preservar a chave do cache de shaders já aquecido (`VICTORY_TRANSLATOR`).

## Créditos

O AconteseNvidia é feito sobre o trabalho de muita gente; o histórico completo de commits está nos repositórios de origem.

- **[VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)**, de trustno1-coder: a base, com o DLSS, a geração de quadros, o menu F1 e o painel F3. Por ele vêm:
  - **[foxhound](https://github.com/readmet3xt-lab/foxhound)**, de readmet3xt-lab;
  - **[VIctory](https://github.com/Marvisak/VIctory)**, de Marvisak e contribuidores: o carregador, os serviços do runtime, o back end Direct3D 12 e o recompilador de shaders;
  - **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**, **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**, **codec-d/cool_fox**, **[DexNom/VIctory](https://github.com/DexNom/VIctory)**, **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)** e os demais forks citados por eles;
  - Leonida, Kelvaroq, Neptune e o [XCL](https://github.com/ivall/xcl), de ivall: projetos comparados ao longo do caminho. O carregador traz código portado do XCL (ver Licença);
  - quem mandou pull requests a esses projetos.
- **[sixmoon](https://github.com/srmooon/sixmoon)**, de srmoon (GPL-3.0-or-later): o desenho do menu F1 com as fontes do Windows sobre a imagem (`crates/victory-gpu/src/host/ui.rs`, com o crédito no cabeçalho).
- **VIctory Brasil**: o launcher AconteseNvidia, as otimizações de CPU/envio/VRAM e o menu F1 em português.
- NVIDIA Streamline, DLSS e Reflex são da NVIDIA; o DirectX 12 Agility SDK é da Microsoft. Ambos são baixados das fontes oficiais, sob as licenças dos donos, e não fazem parte deste repositório.
- Boa parte do código foi escrita com [Claude Code](https://claude.com/claude-code).

## Licença

Distribuído sob **GPL-3.0-or-later** ([LICENSE](LICENSE)), como o VIctory e os forks de origem. Detalhes sobre a política de ativos em [docs/asset-policy.md](docs/asset-policy.md). O carregador traz código portado do [XCL](https://github.com/ivall/xcl) (GPL-2.0-only), declarado no cabeçalho de `crates/victory-loader/src/console_insn.rs`.

O AconteseNvidia não é afiliado à Rockstar Games, à Take-Two, à Microsoft nem à NVIDIA. Todas as marcas pertencem aos seus donos.

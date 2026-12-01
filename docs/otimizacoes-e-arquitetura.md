# Otimizações, Arquitetura do Launcher e Engenharia Reversa — AconteseNvidia

Documento técnico de referência do projeto com foco em quatro pilares:
1. Como o launcher (`apps/acontese`) foi construído e orquestra a execução.
2. O que já foi otimizado em CPU, thread de envio, `write watch`, memória e cache de shaders (V15–V17).
3. Achados conceituais de engenharia reversa do executável do título (`game_scarlett_master.exe`, 1.0.2.1), sem inclusão de endereços, RVAs, bytes ou hashes privados do jogo.
4. Diagnóstico atualizado e frentes abertas para consolidar **30 FPS nativos (FG OFF)** de dia e resolver a queda noturna.

---

## 1. Arquitetura e Funcionamento do Launcher (`apps/acontese`)

O launcher (`AconteseNvidia.exe`, ~1,37 MB em release) é uma aplicação Win32 pura escrita em Rust sobre `windows-sys`, compilada sem runtime `async` nem frameworks web externos.

### 1.1 Organização modular (`apps/acontese/src/`)
| Arquivo | Função |
|---|---|
| `main.rs` | Ponto de entrada GUI/CLI (`--play`, geração/conferência de chaves de pacote) |
| `ui/mod.rs`, `ui/gfx.rs`, `ui/telas.rs` | Loop Win32, renderização GDI de canvas RGBA em CPU, abas (*Início*, *Configurações*, *Instalação*, *Sistema*) e navegação por mouse, teclado e controle Xbox |
| `config.rs` | Persistência portátil de caminhos em `AconteseNvidia.toml` e leitura/escrita atômica do arquivo de opções compartilhado (`acontese\config\acontese.txt`) |
| `settings.rs` | Sincronização de variáveis com o menu F1 em jogo (`victory-gpu/src/host/menu.rs`) |
| `install.rs` | Descoberta da pasta do jogo, verificação de espaço, preparo de shaders (`victory preload`), instalação do Agility SDK e gerência de diretórios |
| `nvidia.rs` | Download e validação de assinatura dos binários oficiais NVIDIA Streamline / DLSS |
| `launch.rs` | Construção da linha de comando e variáveis de ambiente de execução (`victory play`), cálculo dinâmico de threads de CPU (`THIN`, `VIEW`, `UNDER`, `LAND`) e detecção de falhas imediatas |
| `icone.rs` | Extração e leitura da capa/ícone diretamente da instalação do título do usuário |
| `mover.rs`, `dialog.rs`, `net.rs` | Migração portátil entre pastas, diálogos nativos Windows e cliente HTTP via WinHTTP |

### 1.2 Fluxo de inicialização e paridade Launcher ↔ Menu F1
1. **Pasta portátil:** ao abrir, o launcher resolve `AconteseNvidia.toml` ao lado do `.exe` e organiza cache (`acontese\cache\`), dados/saves/logs (`acontese\dados\`), SDKs NVIDIA (`acontese\nvidia\`) e config (`acontese\config\acontese.txt`).
2. **Suporte ao Windows 10 (D3D12 Agility SDK):** ao detectar Windows 10, garante `D3D12Core.dll` oficial da Microsoft (NuGet) na pasta do motor sem DLLs de camada de debug (`d3d12SDKLayers.dll`), corrigindo crashes de boot e falha no `preload`.
3. **Cache de shaders controlado:** executa `victory preload` lendo progresso em tempo real e barra percentual antes do jogo, evitando compilação em tempo real durante o gameplay.
4. **Menu F1 sincronizado:** as alterações feitas em **F1** gravam diretamente no mesmo `acontese.txt` lido pelo `launch.rs`; opções marcadas como *AO REINICIAR* relançam o título via `AconteseNvidia.exe --play`.

---

## 2. Otimizações Já Implementadas (CPU, Envio, Memória e Cache)

### 2.1 Operação V15 — Redução do caminho crítico de CPU (`v036-06`)
As medições mostraram que a thread de envio (`victory-submit`) e a contenção na varredura de texturas impediam o jogo de sustentar 30 FPS mesmo quando a GPU ainda tinha margem (~65% de uso).

Principais mudanças implementadas no motor:
- **Varredura de texturas incremental (`VICTORY_SWEEP_CURSOR`, `resource.rs`):** antes, sob pressão de RAM do host, `let_go_idle` remontava `by_age` e varria ~87–93 mil texturas inteiras por passada segurando o lock da tabela (~33–64 ms por olhada). Passou a usar cursor incremental com orçamento de tempo por passada.
- **Refresh seletivo e menos hashing (`VICTORY_REFRESH_FAST`, `VICTORY_TEX_HASH_EVERY`, `host.rs`/`shadow.rs`/`texture.rs`):** reduz trabalho repetido em segmentos ativos e espaça re-hashing de conteúdo de texturas estáticas.
- **Escalonamento fora da thread de envio (`VICTORY_LAND_ASIDE`, `VICTORY_PRELUDE_AHEAD`, `VICTORY_LIST_CLOSED_POOL`, `VICTORY_SUBMIT_SPLIT`, `VICTORY_SEND_BESIDE`, `VICTORY_COPY_BESIDE`, `VICTORY_STORE_BESIDE`):** move reset/reciclagem de listas D3D12, geração de prelúdios e cópias auxiliares para threads trabalhadoras dedicadas, mantendo a thread de submissão livre para alimentar a GPU.
- **Descoberta importante em NVIDIA (`VICTORY_PORT_CONSTANTS=0`):** ler buffers de constantes diretamente da RAM do host via PCIe (`PORT_CONSTANTS=1`) dobrou o tempo de GPU em cidade pesada (`18,05 → 37,35 ms`) por tráfego de barramento e estouro de descritores. Foi fixado desligado no perfil padrão.

### 2.2 Operação V16 — Correção do vazamento de VRAM na cidade aberta (`v036-07`)
- **Causa raiz corrigida em `resource.rs` (`let_go_idle`):** `idle_sweep_policy` retornava `unmapped_only = false` sob pressão de VRAM, mas `let_go_idle` verificava `if host_idle.is_some()` em vez de `if unmapped_only`, travando a evicção de texturas mapeadas ociosas sempre que o PC tinha menos de 8 GiB de RAM livre.
- **Conjunto de residência calibrado:** `VICTORY_SAMPLED_EVICT=1`, `VICTORY_WINDOWS_BAR_MB=4096`, `VICTORY_CARD_WINDOWS_MB=0`, `VICTORY_TEXTURE_ROOM_PERCENT=70`, `VICTORY_TEXTURE_SOFT_MB=5120`, `VICTORY_LIBRARY_KEEP_MB=0`.
- **Resultado:** eliminou o crescimento progressivo de VRAM (`12,6 → 16,1 GB`) em sessões longas na cidade, estabilizando em `~9,9–12,5 GB` abaixo do orçamento de 15 GB.

### 2.3 Operação V17 — Loteamento de `write watch`, KBM e cache estável (`v036-12` / `v1.0.0`)
- **`write watch` em lote (`VICTORY_OFF_LINE`, `VICTORY_SNAP_BESIDE`, `VICTORY_DUE_INDEX`, `VICTORY_PLACED_FILLS`, `VICTORY_RYZEN_PREP`, `VICTORY_WRITES_FAST`, `VICTORY_TEXBACK_SAME`, `VICTORY_ASK_FIRST`, `VICTORY_WC_BAR`, `VICTORY_HEAP_HOOKS`):** consolidou consultas ao sistema e eliminou remapeamentos repetidos. O custo das threads de guarda caiu **−89%** (`~24 ms → 2,56 ms`).
- **Chave de cache estável (`crates/victory-gpu/src/lock_closure.rs`):** `build.rs` passou a incluir no hash `VICTORY_TRANSLATOR` somente o fecho de crates de que `victory-shader` depende, protegendo o cache pré-traduzido do usuário em builds futuros do motor ou do launcher.
- **Ícones nativos de Teclado e Mouse e simulação 8 GB/16 GB:** suporte visual completo de glifos KBM quando o modo Teclado e Mouse está ativo, e chaves `VICTORY_SIM_VRAM_MB` / `VICTORY_SIM_RAM_MB` para testes controlados em orçamentos de PCs mais modestos.

---

## 3. Achados Conceituais da Engenharia Reversa de `game_scarlett_master.exe`

Análises estáticas e correlações em runtime do executável do título (sem exposição de RVAs/offsets privados neste documento) revelaram alavancas importantes ainda não totalmente exploradas:

1. **Proteções de página CPU-only vs GPU-RW (H50):**
   O jogo mistura alocações que recebem bits explícitos de acesso de GPU (coerentes e não coerentes) com alocações solicitadas apenas com proteção padrão de leitura/escrita de CPU. Hoje a camada de memória trata páginas de CPU simples como potencialmente graváveis pela GPU, gerando tracking de sombra e copy-back desnecessários. Medir e separar essas classes é uma frente direta de economia de CPU e RAM.
2. **Alocação de heaps no boot com páginas de 2 MiB (H45):**
   Múltiplos heaps internos são commitados integralmente na inicialização (~1,6 GB no Series S / ~2,3 GB no Series X) mesmo quando apenas uma fração das páginas é tocada nos primeiros minutos de mundo. Estratégia de reserva + commit sob demanda pode reduzir drasticamente a pressão de memória em máquinas com 16 GB de RAM.
3. **Diferenciação Series S × Series X (`tunables` e BVH — H47, H49, H51):**
   O executável resolve configurações e pools consultando sufixos ordenados por console (do mais específico, Series S ou Series X, ao genérico de Xbox). Boa parte do custo de 3–4× no Series X vem da resolução interna nativa e do orçamento dobrado de BVH/RT; ajustar os tunables corretos permite construir perfis híbridos (ex.: qualidade visual preservada com orçamento reduzido de BVH/pools).
4. **CPU residual de Ray Tracing e arquitetura de filas (H46, H52, H53):**
   Mesmo com Ray Tracing desativado no VIctory, o módulo de BVH é instanciado e conectado ao código do título; além disso, o título envia comandos para 1 fila Direct, 4 filas Compute assíncronas e 1 fila Copy sincronizadas por barreiras entre filas, todas consolidadas hoje numa única fila do host.

---

## 4. Ponto de Situação Atual e Próximas Frentes para 30 FPS Nativos

### Baseline v1.0 (Series S, 540p → 1080p DLSS Desempenho, FG OFF, RT intacto)
- **Dia (cidade andando 150 s):** `32,5 FPS` mediano (`30,8 ms`), `p95 26,0 FPS` (`38,4 ms`), **74% dos quadros ≤ 33,3 ms**, GPU ~69% (`20,0 ms`), guards `2,56 ms`, VRAM `9,9 / 15,3 GB`, RAM comprometida `24,1 GB`.
- **Noite (cidade com iluminação densa):** `12,1 FPS` mediano (`82,4 ms`, mínimo ~6 FPS), GPU saturada em **96–100%** (`82,9 ms`), **0% ≤ 33,3 ms**.

### Plano de ação para as próximas etapas
| Prioridade | Frente | Evidência já coletada | Meta objetiva |
|---|---|---|---|
| **P0 — Noite 6 FPS** | Isolar e corrigir o gargalo dos **2 compute shaders de atlas de luz de partículas** | `VICTORY_CARD_METER_PIPELINES=1` mediu **`51,45 ms/quadro`** apenas nesses 2 CS (~65% do tempo total de GPU à noite) | Investigar na tradução DXIL/lowering wave64→wave32 o motivo da explosão de custo e derrubar o frame time noturno para ≤ 33,3 ms |
| **P1 — 30 FPS travados de dia** | Elevar `p95` diurno (`26 → 30+ FPS`) e cortar micro-engasgos em streaming | Restam quedas pontuais até ~19 FPS em cargas rápidas de área e reenvios frequentes de texturas indexadas | Aplicar separação CPU-only vs GPU-RW (H50), otimizar reenvio de texturas indexadas e perfilar CPU residual do construtor de BVH (H46) |
| **P2 — PCs 8 GB VRAM / 16 GB RAM** | Evitar estouro de VRAM compartilhada e swap excessivo | Simulação com `VICTORY_SIM_VRAM_MB` / `VICTORY_SIM_RAM_MB` mostrou consumo em 22,4 GB de commit mesmo sob limite emulado de 16 GB | Calibrar `TEXTURE_ROOM_PERCENT`, janelas BAR e commit sob demanda (H45) para caber com folga em 8 GB / 16 GB |
| **P3 — Qualidade visual & QoL** | Investigar artefatos remanescentes e fluxos auxiliares | Água em trechos costeiros do Series S e inicialização rara de crash Breakpad no boot | Captura de alvos por quadro (`VICTORY_DUMP_TARGETS=1`) e endurecimento da transição inicial |

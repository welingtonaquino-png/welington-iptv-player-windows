# Welington IPTV Player — Windows Portable (Rust)

Player IPTV nativo e **100% Portable** para **Windows 10/11 (64-bit)** escrito em **Rust + `egui` (GPU nativa) + `libmpv` + SQLite WAL**, projetado para **máxima fluidez (60/120fps)**, **mínimo consumo de memória RAM** (sem Chromium/WebView, sem Garbage Collector) e **conexão direta sem proxy** (suporta servidores `http://` e `https://` inclusive com certificado SSL autoassinado/irregular).

## Como usar (Zero Instalação)
1. Baixe `WelingtonIPTV-Windows-Portable.zip` na aba **Releases**.
2. Extraia em qualquer pasta (ou pendrive).
3. Abra **`WelingtonIPTV.exe`** — todos os dados (perfis, banco SQLite, favoritos, histórico e cache) ficam salvos em `./data/` ao lado do executável, sem gravar no Registro do Windows.

> **Aviso do Windows SmartScreen:** na primeira execução de um `.exe` portátil sem certificado pago, clique em **Mais informações → Executar assim mesmo**.

---

## Principais Recursos (v1.1.0 — Edição Desktop Windows PC)

### Interface Desktop Windows PC & Multitarefa
- **Tipografia Nativa do Windows (`Segoe UI` + `Segoe UI Symbol`):** renderização nítida sem quadradinhos (`□`) de ícones ausentes.
- **Layout 3 Zonas Redimensionável + Modo Teatro (`W`):** arraste as divisórias entre **Categorias | Canais | Prévia** (larguras salvas no `config.json`), recolha a barra de categorias (`◀`/`▶`), filtre categorias instantaneamente ou aperte **`W`** para expandir a prévia do vídeo.
- **Prévia com Controles de Mouse de PC:** ajuste o volume com a **roda do mouse sobre o vídeo**, controle deslizante de volume + Mudo, badge com resolução/FPS/codec real detectado (`1080p 60fps H264`), gravação DVR e captura de tela (`F12`).
- **Mini-Player Flutuante Sem Bordas (`T`):** transforma o player em uma janela compacta **Sempre no Topo** sem barras do Windows — arraste o vídeo com o mouse para posicionar em qualquer canto enquanto trabalha.
- **Arrastar e Soltar (Drag & Drop):** solte arquivos `.srt` / `.ass` / `.vtt` sobre a janela para carregar legendas na hora, ou `.m3u` / `.m3u8` para importar uma playlist local.
- **Menu Rápido de Perfis + Backup Portátil:** troque de perfil direto na barra superior (`Principal ▾`), silencie o áudio automaticamente ao minimizar e exporte/importe backup completo (`.json`) dos perfis e preferências.
- **Visual SKY / Claro TV+ em Tela Cheia (0ms):** clique duplo ou `F` expande instantaneamente sem tela preta, com barra translúcida, **Mini-Guia lateral (`◀`)**, **Guia TV Horizontal (`GUIA TV`)** com **Catch-up Replay (`↺`)** e **Lembretes**.
- **Catálogo de Filmes e Séries + Continuar Assistindo:** clique em qualquer filme ou série (incluindo nos resultados da busca), marque temporadas inteiras como vistas (`✓`), retome de onde parou e avance episódios automaticamente atravessando temporadas (`S01E10 → S02E01`).
- **4 Temas Visuais & Tamanho da Fonte:** **Azul Sky**, **AMOLED Preto Puro**, **Cinema Vermelho** e **Cinema Dark** + escala `Normal`, `+15%` e `+30%`.

### Motor Nativo `libmpv` (Todos os Codecs, DVR & Qualidade de Imagem)
- **Decodificação Universal via GPU (D3D11VA/DXVA2):** `.ts`, `.m3u8`, `.mp4`, `.mkv`, H.264/HEVC/AV1 e áudio **AC-3, E-AC-3, DTS, TrueHD, MP2, AAC, Opus** sem ficar mudo.
- **Gravação DVR Local & Captura de Tela (`F12`):** grave transmissões ao vivo direto em `./data/gravacoes/` (`.ts`) e tire prints em `./data/screenshots/` (`.png`) sem depender de softwares externos.
- **Desentrelaçamento (Deinterlace) & Ajustes de Imagem:** corrija canais entrelaçados (`1080i` esportes/noticiários) e ajuste **Brilho**, **Contraste**, **Saturação** e **Nitidez** em tempo real.
- **Conexão Direta (HTTP e HTTPS irregular):** funciona direto da sua rede residencial, aceitando certificados SSL irregulares de servidores IPTV e acompanhando redirecionamentos `302`.
- **Reconexão Exponencial & Watchdog de Congelamento:** até 8 tentativas automáticas em TV Ao Vivo (5 em VOD), alternando **TS ↔ HLS**, detecção de congelamento silencioso após 14s e reconexão manual (`R`).
- **Catch-up / Timeshift (`↺`):** detecta `tv_archive` (Xtream) e `catchup` (M3U), consulta `get_simple_data_table` e reproduz gravações com fallback automático `/timeshift/...` → `timeshift.php`.
- **Idioma Preferido de Áudio e Legendas:** configure PT/EN/ES/Original e Auto-PT/PT/EN/ES/Desligada respeitando trocas manuais.
- **Nivelador de Volume, Sincronia & Legendas Externas:** filtros `dynaudnorm` / `acompressor` (**Forte**, **Suave**, **Noturno / Voz**, **Desligado**), saída VOD (**Auto**, **Stereo 2.0**, **HDMI Passthrough**), atraso `±0.5s`, legendas locais/URL e busca online no **OpenSubtitles**.

### Perfis Isolados, Pareamento Wi-Fi com Android & Sistema
- **Xtream Codes + M3U/M3U8 (URL ou Arquivo Local):** parser resiliente (BOM UTF-8, avisos PHP e variações de retorno de séries) e URLs escapadas para senhas com `&`, `#`, `@`, `+`, `/`.
- **Multi-Perfis Isolados (+ Modo Kids):** banco SQLite WAL, favoritos, histórico, recents, categorias fixadas/ocultas, afiliadas preferidas (Globo, SBT, Record, Band, RedeTV, Cultura) e PIN independentes por perfil; **Modo Kids** bloqueia `+18` automaticamente com PIN inicial `0000`.
- **Pareamento Local Wi-Fi (PC ↔ Android TV / Celular):** 100% compatível com o protocolo QR Code do app Android (`/pair`, `/export`, `/logs`) para transferir conta, favoritos e histórico na rede local.
- **Lembretes Persistentes de EPG & Sync EPG 12h:** opção de **Notificar** ou **Trocar canal automaticamente** na hora marcada + fallback XMLTV brasileiro e EPG curto sob demanda.
- **Criptografia Portable, Crash Logs Locais & OTA:** credenciais criptografadas com **AES-256-GCM** (`./data/.keystore`), PIN em **SHA-256 com salt**, relatórios locais de erro com mascaramento automático de senhas e atualização OTA via GitHub Releases com verificação **SHA-256**.

---

## Atalhos de Teclado (Desktop PC)
| Tecla | Ação |
|---|---|
| `F` ou `Clique Duplo` | Alternar Tela Cheia |
| `W` | Alternar **Modo Teatro** (oculta categorias e amplia a prévia) |
| `T` | Alternar **Mini-Player Flutuante** sem bordas (Sempre no Topo) |
| `F12` | Salvar **Captura de Tela (Print)** em `./data/screenshots/` |
| `Ctrl+F` | Focar na Busca Global |
| `Ctrl+1` a `Ctrl+6` | Alternar abas (Ao Vivo, Guia TV, Filmes, Séries, Favoritos, Continuar) |
| `Esc` | Fechar menu/overlay, voltar dos detalhes ou sair da Tela Cheia |
| `Espaço` / `K` | Play / Pausar |
| `◀` (Ao Vivo) / `◀ ▶` (VOD) | Abrir Mini-Guia lateral / Avançar ou voltar ±10s |
| `▲ ▼` ou `PageUp` / `PageDown` | Trocar canal (`CH+` / `CH-`) |
| `0` / `1–9` | Canal Anterior (Recall) / Digitar número do canal |
| `Roda do Mouse` / `M` | Volume (na Tela Cheia ou sobre a Prévia) / Mudo |
| `I` | Mostrar/Ocultar Informações Técnicas do Stream |
| `R` | Reconectar stream imediatamente |
| `S` | Configurar Sleep Timer (com opção de fechar o app) |

---

## Compilar localmente
```bash
cargo test
cargo build --release
```
O GitHub Actions (`.github/workflows/build-windows.yml`) roda `cargo test`, `cargo clippy`, compila `WelingtonIPTV.exe` (`x86_64-pc-windows-msvc` com LTO + strip), baixa a `libmpv-2.dll` oficial e publica o `WelingtonIPTV-Windows-Portable.zip` + `version.json` nas *Releases*.

# Welington IPTV Player — Windows Portable (Rust)

Player IPTV nativo e **100% Portable** para **Windows 10/11 (64-bit)** escrito em **Rust + `egui` (GPU nativa) + `libmpv` + SQLite WAL**, projetado para **máxima fluidez (60/120fps)**, **mínimo consumo de memória RAM** (sem Chromium/WebView, sem Garbage Collector) e **conexão direta sem proxy** (suporta servidores `http://` e `https://` inclusive com certificado SSL autoassinado/irregular).

## Como usar (Zero Instalação)
1. Baixe `WelingtonIPTV-Windows-Portable.zip` na aba **Releases**.
2. Extraia em qualquer pasta (ou pendrive).
3. Abra **`WelingtonIPTV.exe`** — todos os dados (perfis, banco SQLite, favoritos, histórico e cache) ficam salvos em `./data/` ao lado do executável, sem gravar no Registro do Windows.

> **Aviso do Windows SmartScreen:** na primeira execução de um `.exe` portátil sem certificado pago, clique em **Mais informações → Executar assim mesmo**.

---

## Principais Recursos (v1.0.0 — Paridade Completa com Android v5.8.0)

### Interface GPU Nativa & Navegação Fluida
- **Layout 3 Zonas na TV Ao Vivo + Tela Cheia Instantânea (0ms):** categorias à esquerda, lista virtualizada de canais com EPG ao vivo no centro (suporta 50.000+ canais sem engasgos) e **Mini-Player GPU** à direita — clique duplo expande para tela cheia sem tela preta.
- **Visual SKY / Claro TV+ sobre o vídeo:** barra inferior translúcida (número do canal, logo, programa atual, barra de progresso, *A seguir*, relógio e favoritos) e **Mini-Guia lateral transparente (`◀`)** renderizados em GPU por cima do vídeo sem piscar.
- **Modo Janela Mini Sempre no Topo (`T`):** transforma o player em uma janela compacta flutuante para assistir enquanto trabalha.
- **Guia TV Horizontal (`GUIA TV`):** grade de programação por horário com linha *AGORA*, clique em programas passados para **Catch-up Replay (`↺`)** e futuros para **Lembretes (`🔔`)**.
- **Prateleira Continuar Assistindo & Detalhes:** faixa horizontal no topo de **Filmes** e **Séries**, tela de detalhes de filme com títulos relacionados, tela Hero de séries com temporadas, selo `✓ Visto` e próximo episódio automático atravessando temporadas (`S01E10 → S02E01`).
- **4 Temas Visuais & Tamanho da Fonte:** **Azul Sky**, **AMOLED Preto Puro**, **Cinema Vermelho** e **Cinema Dark** + escala `Normal`, `+15%` e `+30%`.

### Motor Nativo `libmpv` (Todos os Codecs, Zero Proxy)
- **Decodificação Universal via GPU (D3D11VA/DXVA2):** `.ts`, `.m3u8`, `.mp4`, `.mkv`, H.264/HEVC/AV1 e áudio **AC-3, E-AC-3, DTS, TrueHD, MP2, AAC, Opus** sem ficar mudo.
- **Conexão Direta (HTTP e HTTPS irregular):** funciona direto da sua rede residencial, aceitando certificados SSL irregulares de servidores IPTV e acompanhando redirecionamentos `302`.
- **Reconexão Exponencial & Watchdog de Congelamento:** até 8 tentativas automáticas em TV Ao Vivo (5 em VOD), alternando **TS ↔ HLS**, detecção de congelamento silencioso após 14s e reconexão manual (`R`).
- **Catch-up / Timeshift (`↺`):** detecta `tv_archive` (Xtream) e `catchup` (M3U), consulta `get_simple_data_table` e reproduz gravações com fallback automático `/timeshift/...` → `timeshift.php`.
- **Idioma Preferido de Áudio e Legendas:** configure PT/EN/ES/Original e Auto-PT/PT/EN/ES/Desligada respeitando trocas manuais.
- **Nivelador de Volume, Sincronia & Legendas Externas:** filtros `dynaudnorm` / `acompressor` (**Forte**, **Suave**, **Noturno / Voz**, **Desligado**), saída VOD (**Auto**, **Stereo 2.0**, **HDMI Passthrough**), atraso `±0.5s`, arquivos `.srt`/`.ass`/`.vtt` locais ou URL e busca online no **OpenSubtitles**.

### Perfis Isolados, Pareamento Wi-Fi com Android & Sistema
- **Xtream Codes + M3U/M3U8 (URL ou Arquivo Local):** URLs escapadas para senhas com `&`, `#`, `@`, `+`, `/`.
- **Multi-Perfis Isolados (+ Modo Kids):** banco SQLite WAL, favoritos, histórico, recents, categorias fixadas/ocultas, afiliadas preferidas (Globo, SBT, Record, Band, RedeTV, Cultura) e PIN independentes por perfil; **Modo Kids** bloqueia `+18` automaticamente com PIN inicial `0000`.
- **Pareamento Local Wi-Fi (PC ↔ Android TV / Celular):** 100% compatível com o protocolo QR Code do app Android (`/pair`, `/export`, `/logs`) para transferir conta, favoritos e histórico na rede local.
- **Lembretes Persistentes de EPG (`🔔`) & Sync EPG 12h:** opção de **Notificar** ou **Trocar canal automaticamente** na hora marcada + fallback XMLTV brasileiro.
- **Criptografia Portable, Crash Logs Locais & OTA:** credenciais criptografadas com **AES-256-GCM** (`./data/.keystore`), PIN em **SHA-256 com salt**, relatórios locais de erro com mascaramento automático de senhas e atualização OTA via GitHub Releases com verificação **SHA-256**.

---

## Atalhos de Teclado
| Tecla | Ação |
|---|---|
| `F` ou `Clique Duplo` | Alternar Tela Cheia |
| `Esc` | Fechar menu/overlay ou sair da Tela Cheia |
| `Espaço` / `K` | Play / Pausar |
| `◀` (Ao Vivo) / `◀ ▶` (VOD) | Abrir Mini-Guia lateral / Avançar ou voltar ±10s |
| `▲ ▼` ou `PageUp` / `PageDown` | Trocar canal (`CH+` / `CH-`) |
| `0` / `1–9` | Canal Anterior (Recall) / Digitar número do canal |
| `Roda do Mouse` / `M` | Volume / Mudo |
| `T` | Alternar Janela Mini **Sempre no Topo** |
| `I` | Mostrar/Ocultar Informações Técnicas do Stream |
| `R` | Reconectar stream imediatamente |
| `S` | Configurar Sleep Timer |

---

## Compilar localmente
```bash
cargo test
cargo build --release
```
O GitHub Actions (`.github/workflows/build-windows.yml`) roda `cargo test`, `cargo clippy`, compila `WelingtonIPTV.exe` (`x86_64-pc-windows-msvc` com LTO + strip), baixa a `libmpv-2.dll` oficial e publica o `WelingtonIPTV-Windows-Portable.zip` + `version.json` nas *Releases*.

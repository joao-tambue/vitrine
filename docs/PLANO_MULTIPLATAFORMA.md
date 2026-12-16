# Plano: Vitrine no Windows, no Linux e depois no macOS

Objetivo: a Vitrine instala-se e funciona por completo (importar, editar,
exportar e **gravar o ecrã**) em Windows e Linux, com um instalador pequeno e
sem passos manuais. O macOS vem a seguir, com a mesma base.

---

## 1. Ponto de partida (dezembro 2026)

| Peça | Estado |
|---|---|
| App Tauri v2 (Rust + React/TypeScript) | Feita, testada no Windows em modo dev |
| Importar, editar, exportar (FFmpeg externo) | Funciona no Windows |
| Gravação de ecrã | Só Windows (`gdigrab`); noutros sistemas a lista de fontes vem vazia |
| Pré-visualização de vídeos | Pensada para WebView2 (Chromium); no Linux o WebKitGTK pode não reproduzir H.264 |
| FFmpeg | Requisito externo: o utilizador tem de o instalar |
| Molduras reais | Descarregadas por um script Node (`npm run frames:fetch`), só serve para quem programa |
| Instaladores, CI, assinatura, atualizações | Nada feito; o repositório não tem commits nem remoto |

---

## 2. Princípios

1. **Leve.** O Tauri usa o webview do sistema (WebView2, WebKitGTK, WKWebView),
   por isso a app em si fica perto de 10 MB. O que pesa é o FFmpeg: vai numa
   versão mínima compilada só com o que a Vitrine usa (secção 4). Metas:
   - instalador Windows (NSIS) ≤ 25 MB;
   - `.deb` ≤ 20 MB (FFmpeg do sistema);
   - AppImage ≤ 35 MB;
   - `.dmg` ≤ 30 MB;
   - RAM em repouso < 150 MB.
2. **Nada para configurar.** O FFmpeg vem com a app (exceto no `.deb`/`.rpm`,
   onde é uma dependência do pacote), e as molduras descarregam-se dentro da
   app, com um botão.
3. **Uma base de código.** O que muda por sistema fica atrás de uma interface
   comum em Rust (`capture::Backend`). O frontend não sabe em que sistema está,
   só pergunta o que é suportado.
4. **Licenças limpas.** O FFmpeg distribuído é LGPL (sem libx264). As molduras
   da Apple nunca vão no instalador.

---

## 3. Arquitetura alvo

```
┌──────────────────────── Frontend (React + TS, igual em todo o lado) ───────────────────────┐
│ Home / Editor / Timeline / Inspector / Gravação         api.ts ⇄ comandos Tauri            │
└────────────────────────────────────────────────────────────────────────────────────────────┘
┌──────────────────────── Backend Rust (src-tauri) ──────────────────────────────────────────┐
│ media.rs   probe + cópia de pré-visualização (codec escolhido conforme o webview)          │
│ export.rs  grafo de filtros FFmpeg (igual em todos os sistemas)                            │
│ frames.rs  deteção do ecrã nas molduras + miniaturas + download da biblioteca (novo)       │
│ tools.rs   encontra o FFmpeg (sidecar primeiro) e escolhe o codificador H.264              │
│ capture/   trait Backend { sources(), start(), stop(), exclude_window() }                  │
│   ├─ windows.rs   gdigrab  →  depois Windows.Graphics.Capture                              │
│   ├─ linux_x11.rs x11grab                                                                  │
│   ├─ linux_wayland.rs  portal ScreenCast + PipeWire → FFmpeg (rawvideo por stdin)          │
│   └─ macos.rs     sidecar Swift (ScreenCaptureKit)                                         │
└────────────────────────────────────────────────────────────────────────────────────────────┘
   Sidecars (src-tauri/binaries/, via `bundle.externalBin`):
     ffmpeg-<target>, ffprobe-<target>      FFmpeg mínimo LGPL
     vitrine-capture-<target> (só macOS)    Swift + ScreenCaptureKit
```

### Ferramentas e linguagens além de Rust e TypeScript

| Ferramenta / linguagem | Para quê | Onde |
|---|---|---|
| **Shell (bash) + toolchain C** | Compilar um FFmpeg mínimo LGPL por sistema | `tools/ffmpeg/build.sh`, executado na CI |
| **PowerShell** | Utilitários no Windows (por exemplo verificar a assinatura do instalador) | `tools/windows/` |
| **Swift** (só macOS) | Gravação com ScreenCaptureKit e escrita do MP4 com AVAssetWriter | `tools/macos-capture/` (Swift Package) |
| **GitHub Actions** | Compilar, testar e publicar os 3 sistemas | `.github/workflows/` |
| **`tauri-apps/tauri-action`** | Gerar instaladores e o `latest.json` das atualizações | workflow de release |
| **Crates Rust:** `ashpd` (portal Wayland), `pipewire` (frames do PipeWire), `x11rb` (janelas X11), `windows-capture` (fase 2, Windows) | Gravação nativa | `src-tauri/Cargo.toml`, por `cfg(target_os)` |
| **Plugins Tauri:** `updater`, `process` | Atualizações automáticas assinadas | `src-tauri` |
| **Docker / VMs** (opcional) | Testar distros Linux limpas | localmente |

---

## 4. FFmpeg: incluído, pequeno e LGPL

Hoje a app procura o FFmpeg no sistema. Para não haver passos manuais, passa
a trazer o seu próprio FFmpeg como *sidecar* do Tauri.

**Porque compilar um FFmpeg próprio:** um FFmpeg estático "completo" tem
80 a 130 MB. A Vitrine só usa:
- demuxers: mov/mp4, matroska/webm, avi, image2/png;
- decoders: h264, hevc, vp8, vp9, av1 (dav1d), prores, png, aac, mp3, opus;
- filtros: scale, crop, alphamerge, overlay, format, color, setsar, null;
- encoders: aac e o H.264 do sistema;
- dispositivos de entrada: gdigrab no Windows, x11grab no Linux.

Com `--disable-everything` mais esta lista, cada binário fica em 8 a 15 MB.

**Codificador H.264 sem GPL (sem libx264):**

| Sistema | Codificador | Observações |
|---|---|---|
| Windows | `h264_mf` (Media Foundation) | Já é o fallback atual; usa a GPU quando há |
| macOS | `h264_videotoolbox` | Hardware, excelente qualidade |
| Linux | `libopenh264` (Cisco) e `h264_vaapi` quando houver GPU | O OpenH264 é BSD; o binário da Cisco cobre as patentes |

**Tarefas**
- [ ] `tools/ffmpeg/build.sh <target>`: configure mínimo, `--enable-static`,
      `--disable-gpl --disable-nonfree`; gera `ffmpeg-<triple>` e
      `ffprobe-<triple>` (nomes que o Tauri exige para sidecars).
- [ ] Job de CI que compila e guarda os binários em cache por versão do FFmpeg
      (só recompila quando a versão muda).
- [ ] `tauri.conf.json` → `bundle.externalBin: ["binaries/ffmpeg", "binaries/ffprobe"]`.
- [ ] `tools.rs`: procurar primeiro o sidecar (ao lado do executável); manter
      a procura no PATH como plano B; ordem de codificadores
      `h264_mf | h264_videotoolbox | h264_vaapi | libopenh264 | libx264`.
- [ ] `export.rs::encoder_args`: parâmetros de qualidade para `libopenh264`
      (`-b:v`, `-maxrate`) e `h264_vaapi` (`-vaapi_device`, `format=nv12,hwupload`).
- [ ] Incluir no instalador um `THIRD_PARTY_NOTICES.md` com a licença LGPL e
      um link para o código-fonte e o script de compilação usados.

**Pacotes `.deb`/`.rpm`:** não incluem o sidecar e declaram
`ffmpeg` como dependência (`bundle.linux.deb.depends`). O pacote fica mais
pequeno e as atualizações de segurança vêm do sistema. A AppImage inclui o sidecar.

---

## 5. Molduras dentro da app (sem Node)

O script `scripts/fetch-frames.mjs` passa para Rust, para quem instala a app
não precisar de Node.

- [ ] `frames.rs`: comando `download_frame_library(groups)` com o mesmo
      catálogo do script (Apple a partir do Monkr com commit fixo; Pixel do AOSP).
      Para o WebP do AOSP: ativar a feature `webp` do crate `image`, converter
      para PNG em Rust e dispensar o FFmpeg nesse passo.
- [ ] Progresso por evento (`frames-progress`), cancelável, retoma o que falta.
- [ ] No painel de molduras, um botão "Descarregar molduras reais (≈80 MB)"
      com escolha de grupos e o aviso de licença da Apple antes de descarregar.
- [ ] Verificar o tamanho e o SHA-256 de cada ficheiro (lista fixa no código)
      para que nada mude sem darmos conta.
- [ ] Manter `npm run frames:fetch` para desenvolvimento, a chamar o mesmo
      código (um binário `cargo run --bin fetch-frames`) para não haver duas
      implementações.

---

## 6. Windows

### 6.1 Instalador (já possível)
- [ ] `bundle.targets: ["nsis"]` no Windows. O NSIS é mais pequeno que o MSI;
      o MSI só se alguém precisar de o instalar em empresas via GPO.
- [ ] `bundle.windows.webviewInstallMode: { type: "downloadBootstrapper" }`
      (o Windows 11 já tem o WebView2; o Windows 10 descarrega-o, ~1.8 MB).
- [ ] `bundle.windows.nsis.installMode: "currentUser"` (não pede admin).
- [ ] Testar em Windows 10 22H2 e Windows 11 24H2, em 100 %, 125 % e 150 % de escala,
      e com dois monitores (incluindo um à esquerda do principal, com coordenadas negativas).

### 6.2 Assinatura de código (sem o aviso SmartScreen)
- Opções: **Azure Trusted Signing** (~10 USD/mês, o mais simples hoje) ou
  **SignPath Foundation** (grátis para open source).
- [ ] Assinar o `.exe` do instalador e o da app na CI
      (`bundle.windows.signCommand`).

### 6.3 Gravação (melhorias)
O `gdigrab` funciona, mas usa bastante CPU acima de 1080p e não capta alguns
conteúdos protegidos (DRM).
- [ ] Fase 2: backend `Windows.Graphics.Capture` (crate `windows-capture`),
      que capta pela GPU com o cursor e grava diretamente em H.264 via Media
      Foundation. Fica o `gdigrab` como plano B para Windows 10 antigos.
- [ ] Gravar o áudio do sistema (WASAPI loopback) como opção. O FFmpeg não tem
      entrada WASAPI; fazer em Rust (crate `cpal` ou `wasapi`) e juntar no fim.

---

## 7. Linux

### 7.1 Pacotes
- [ ] `bundle.targets`: `deb`, `rpm`, `appimage`.
- [ ] Compilar em **Ubuntu 22.04** (glibc 2.35). Os binários correm em distros
      com glibc igual ou mais recente: Ubuntu 22.04+, Debian 12+, Fedora 36+, Mint 21+.
- [ ] Dependências de compilação na CI:
      `libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev
      libayatana-appindicator3-dev librsvg2-dev libpipewire-0.3-dev libclang-dev`.
- [ ] Dependências do `.deb`: `libwebkit2gtk-4.1-0, ffmpeg,
      gstreamer1.0-plugins-good, gstreamer1.0-libav` (as duas últimas para a
      pré-visualização de vídeo).
- [ ] A AppImage traz o FFmpeg; para a pré-visualização, ver 7.3.

### 7.2 Gravação de ecrã

Há dois mundos no Linux, e a app deteta qual está ativo por
`XDG_SESSION_TYPE` e `WAYLAND_DISPLAY`.

**X11 (mais simples, primeiro):**
- [ ] `capture/linux_x11.rs`: monitores via RandR, janelas via
      `_NET_CLIENT_LIST` + `_NET_WM_NAME` (crate `x11rb`). Gravar com FFmpeg
      `-f x11grab -video_size WxH -i :0.0+X,Y`. O resto (args do codificador,
      parar com `q`) reaproveita o código do Windows.
- [ ] A barra flutuante não pode ser excluída da gravação no X11 (não existe
      API para isso). Por isso: ao gravar uma janela não há problema; ao gravar
      o ecrã inteiro, a barra muda para o canto de outro monitor ou minimiza-se,
      e o fim da gravação faz-se por atalho global (plugin
      `tauri-plugin-global-shortcut`, por exemplo Ctrl+Shift+F9) ou pelo ícone na
      bandeja do sistema.

**Wayland (GNOME 42+, KDE 5.27+; é o padrão no Ubuntu e no Fedora):**
- [ ] `capture/linux_wayland.rs`: pedir a captura através do portal
      `org.freedesktop.portal.ScreenCast` (crate `ashpd`). O próprio sistema
      mostra o seletor de ecrã/janela; a lista de fontes da Vitrine mostra um
      único item, "Escolher ecrã ou janela…".
- [ ] Receber os frames do PipeWire (crate `pipewire`) e enviá-los ao FFmpeg
      como `-f rawvideo -pix_fmt bgra -s WxH -r 30 -i -` pelo stdin. Não
      depender de uma entrada PipeWire no FFmpeg, porque ainda não existe em todas as versões.
- [ ] Guardar o `restore_token` do portal para não perguntar de novo no
      mesmo ecrã.
- [ ] A barra flutuante: o portal no GNOME já não capta janelas de outras
      apps quando se escolhe uma janela; no ecrã inteiro aplica-se a mesma
      solução do X11 (atalho/bandeja).

### 7.3 Pré-visualização no WebKitGTK
O WebKitGTK reproduz vídeo através do GStreamer. Sem `gstreamer1.0-libav` não
reproduz H.264.
- [ ] Ao arrancar, o frontend testa `video.canPlayType('video/mp4; codecs="avc1.42E01E"')`
      e `'video/webm; codecs="vp8"'` e envia o resultado ao backend.
- [ ] `media.rs::webview_can_play` passa a usar esse resultado em vez da
      regra fixa "Chromium"; se não houver H.264, a cópia de pré-visualização é
      **WebM VP8** (`libvpx` é BSD; `-deadline realtime -cpu-used 8` para ser rápido).
- [ ] Na AppImage: incluir os plugins GStreamer necessários
      (`linuxdeploy-plugin-gstreamer`) ou contar com o fallback VP8.
- [ ] A exportação não depende disto: lê sempre o ficheiro original.

### 7.4 Testes manuais
- Ubuntu 24.04 (GNOME, Wayland e X11), Fedora 41 (KDE Wayland),
  Debian 12 (X11), Linux Mint 22 (Cinnamon, X11).
- Escala 100 % e 200 %, dois monitores.

---

## 8. macOS (passo seguinte)

### 8.1 Gravação: sidecar em Swift
O ScreenCaptureKit (macOS 12.3+) é a API certa. Faz a captura pela GPU, inclui
o cursor e o áudio do sistema, e **permite excluir as janelas da própria app**,
por isso a barra flutuante nunca aparece no vídeo. Chamá-lo diretamente de
Rust é possível, mas é muito mais simples num pequeno executável Swift:

- [ ] `tools/macos-capture/` (Swift Package, CLI `vitrine-capture`):
  - `vitrine-capture list` → JSON com ecrãs e janelas (mesmo formato do `Source` atual);
  - `vitrine-capture record --display <id> | --window <id> --fps 30 --out file.mp4`
    → grava com `SCStream` + `AVAssetWriter` (H.264 em hardware); `q` no stdin para parar.
- [ ] `capture/macos.rs` chama o sidecar, tal como hoje chama o FFmpeg.
- [ ] Na primeira gravação, explicar a permissão "Gravação de ecrã"
      (Definições do Sistema → Privacidade e Segurança) e abrir esse painel.

### 8.2 Pacote, assinatura e notarização
- [ ] Binário universal (`--target universal-apple-darwin`); `.dmg`.
- [ ] `Info.plist`: `NSScreenCaptureUsageDescription`, `NSMicrophoneUsageDescription`.
- [ ] Conta Apple Developer (99 USD/ano): assinar com "Developer ID Application",
      com hardened runtime, e notarizar na CI (`APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`).
      Sem isto, o Gatekeeper bloqueia a app descarregada.
- [ ] FFmpeg mínimo com `videotoolbox`, compilado para arm64 e x86_64 e juntado com `lipo`.

---

## 9. CI/CD e atualizações

**Repositório:** criar o repositório GitHub da Vitrine (a definir: conta e se
é público). Primeiro commit com o código atual.

**Workflows**
- `ci.yml` (cada push/PR): `npm ci`, `npm test`, `tsc`, `cargo fmt --check`,
  `cargo clippy -D warnings`, `cargo test` em `windows-latest`, `ubuntu-22.04`
  e `macos-latest`.
- `ffmpeg.yml` (manual/semanal): compila os sidecars e publica-os como
  artefactos com hash; a release usa a versão fixada.
- `release.yml` (tag `v*`): matriz Windows / Linux / macOS com
  `tauri-apps/tauri-action`, assina, cria uma GitHub Release em rascunho com
  `.exe`, `.deb`, `.rpm`, `.AppImage`, `.dmg`, `SHA256SUMS` e `latest.json`.

**Atualizações automáticas**
- [ ] `tauri-plugin-updater` + par de chaves (`tauri signer generate`); a
      chave privada só nos secrets da CI; a app verifica o `latest.json` da
      última release ao arrancar e pergunta antes de instalar.
- [ ] O `.deb`/`.rpm` não se atualiza sozinho (gestor de pacotes); mais
      tarde, um repositório APT/RPM ou publicação no Flathub.

**Versões:** uma só fonte (`package.json` → `tauri.conf.json` lê
`"version": "../package.json"`), SemVer, CHANGELOG.md.

---

## 10. Fases e critérios de conclusão

| Fase | Entrega | Pronto quando… |
|---|---|---|
| **0. Base** | Repositório GitHub, `ci.yml` verde nos 3 sistemas, `cargo fmt`/`clippy` limpos | Um PR corre os testes em Windows, Linux e macOS |
| **1. Windows instalável** | NSIS, FFmpeg sidecar LGPL, molduras descarregadas pela app | Num Windows limpo: instalar → gravar → editar → exportar sem instalar mais nada; instalador ≤ 25 MB |
| **2. Linux sem gravação** | `.deb`/`.rpm`/AppImage, pré-visualização com fallback VP8 | Ubuntu 24.04 e Fedora 41: importar → editar → exportar |
| **3. Linux com gravação** | X11 (x11grab) e Wayland (portal + PipeWire), atalho/bandeja para parar | Gravar ecrã e janela em GNOME Wayland, KDE Wayland e X11 |
| **4. Release e atualizações** | `release.yml`, assinatura Windows, updater | Tag `v0.2.0` → Release com todos os instaladores; a versão anterior atualiza-se sozinha |
| **5. macOS** | Sidecar Swift, `.dmg` universal assinado e notarizado | Num Mac limpo (Apple Silicon e Intel): instalar sem avisos → gravar → exportar |
| **6. Melhorias** | Windows.Graphics.Capture, áudio do sistema/microfone, Flathub | — |

Ordem recomendada: 0 → 1 → 2 → 3 → 4 → 5. As fases 2 e 3 podem avançar em
paralelo com a 4 depois de a CI de Linux existir.

---

## 11. Riscos e decisões em aberto

| Risco / decisão | Mitigação / recomendação |
|---|---|
| Qualidade do `h264_mf` / OpenH264 inferior ao x264 | Bitrate mais alto por defeito; opção "usar FFmpeg do sistema" para quem tem x264 instalado (o código atual já sabe procurá-lo) |
| Wayland varia por ambiente gráfico | Testar GNOME e KDE; fallback para X11 quando `XDG_SESSION_TYPE=x11`; mensagem clara se o portal não existir |
| WebKitGTK sem codecs | Fallback VP8 (7.3) |
| Custo da assinatura (Windows ~120 USD/ano, Apple 99 USD/ano) | Fases 1–3 podem sair sem assinatura (com aviso na página de download); assinar na fase 4/5 |
| Licença das molduras da Apple | Nunca no instalador; download pela app com aviso; as do Pixel (Apache 2.0) podem ser incluídas se fizer sentido |
| Instalador crescer | Medir o tamanho na CI e falhar se passar das metas da secção 2 |

**Decisões que precisam do dono do projeto**
1. Conta/organização GitHub e se o repositório é público.
2. Licença da Vitrine (sugestão: MIT ou Apache-2.0; compatíveis com o FFmpeg LGPL dinâmico ou como executável separado).
3. Orçamento para certificados (Windows e Apple) e em que fase.
4. Se o Flathub entra no plano (bom alcance no Linux, mas obriga a um manifesto próprio).

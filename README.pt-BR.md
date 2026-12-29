<p align="center">
  <img src="assets/logo.png" alt="Logo do Astatine" width="180" />
</p>

<h1 align="center">Astatine</h1>

<p align="center">
  Uma barra de status minimalista para compositores Wayland, feita para Hyprland e inspirada na Waybar.
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>Português (BR)</strong>
</p>

---

Escrita em Rust puro com `smithay-client-toolkit`, `tiny-skia` e `fontdue`. É distribuída como um único binário Linux (`x86_64`) pronto para rodar, com fonte embutida (`Poppins-Regular`) e um gato animado que reage ao uso de CPU.

<p align="center">
  <img src="assets/v0.7.0-beta/preview.gif" alt="Prévia animada do Astatine (v0.1.0)" width="100%" />
  <br />
  <sub>Prévia animada da <code>v0.1.0</code> (novo fundo editorial fosco, clima, mixer de áudio/microfone, layout de teclado, calendário, painel CPU/RAM e capa mais nítida ao expandir)</sub>
</p>

<p align="center">
  <img src="assets/v0.7.0-beta/preview.png" alt="Prévia estática do Astatine (v0.1.0)" width="100%" />
  <br />
  <sub>Prévia estática da <code>v0.1.0</code> (temas <code>gold</code>, <code>tokyo-night</code>, <code>catppuccin</code>, <code>emerald</code> + todos os cartões expansíveis e fundo fosco refinado)</sub>
</p>

<details>
  <summary>Prévias anteriores (<code>v0.6.0-beta</code>, <code>v0.1.0-beta.5</code>, <code>v0.1.0-beta.4</code>, <code>v0.1.0-beta.3</code>, <code>v0.1.0-beta.2</code>)</summary>
  <p align="center">
    <strong><code>v0.6.0-beta</code></strong><br />
    <img src="assets/v0.6.0-beta/preview.gif" alt="Prévia animada do Astatine (v0.6.0-beta)" width="100%" />
    <img src="assets/v0.6.0-beta/preview.png" alt="Prévia do Astatine (v0.6.0-beta)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.5</code></strong><br />
    <img src="assets/v0.1.0-beta.5/preview.gif" alt="Prévia animada do Astatine (v0.1.0-beta.5)" width="100%" />
    <img src="assets/v0.1.0-beta.5/preview.png" alt="Prévia do Astatine (v0.1.0-beta.5)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.4</code></strong><br />
    <img src="assets/v0.1.0-beta.4/preview.gif" alt="Prévia animada do Astatine (v0.1.0-beta.4)" width="100%" />
    <img src="assets/v0.1.0-beta.4/preview.png" alt="Prévia do Astatine (v0.1.0-beta.4)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.3</code></strong><br />
    <img src="assets/v0.1.0-beta.3/preview.gif" alt="Prévia animada do Astatine (v0.1.0-beta.3)" width="100%" />
    <img src="assets/v0.1.0-beta.3/preview.png" alt="Prévia do Astatine (v0.1.0-beta.3)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.2</code></strong><br />
    <img src="assets/v0.1.0-beta.2/preview.png" alt="Prévia do Astatine (v0.1.0-beta.2)" width="100%" />
  </p>
</details>

## Recursos

- **Esquerda**: Gato animado fora das pílulas com proporções equilibradas e transições suaves (`Sleeping`, `Awake`, `Walking`, `Agitated`), botão clicável de **pesquisa de programas** (`🔍`, scanner `.desktop` em Rust puro com filtro em tempo real pelo teclado, navegação `↑`/`↓`, `Enter` para abrir e `Esc` para fechar), pílula unificada `CPU xx% | RAM xx%` clicável (com temperatura opcional via `[metrics] show_temp = true`) que expande em um **cartão de detalhes** (gráfico de histórico de CPU, uso por núcleo, frequência, temperatura, load average, barra segmentada de RAM, buffers, disponível e swap), pílula de workspaces do Hyprland clicáveis (com indicador ativo deslizante) e **pílula de clima** opcional (`wttr.in` assíncrono via `curl`, ícones vetoriais de sol/lua/nuvem/chuva/tempestade/neve; clique para atualizar, oculta automaticamente offline)
- **Centro**: Ilha multitarefas de música via MPRIS que expande suavemente em um **cartão retangular** ao passar o mouse ou clicar (configurável via `expand = "hover" | "click" | "always" | "never"`). Faz transição da capa desfocada (`mpris:artUrl`, PNG/JPEG/WebP, `file://` local e `http(s)://` assíncrono via `curl`) no modo compacto para uma camada mais nítida (`96×96`) ao expandir, com borda esquerda suavizada e degradê horizontal até o preto puro atrás do título, artista e botões (`⏮ ⏯ ⏭`). Usa `wl_region` no Wayland para que as áreas transparentes ao lado dos cartões expandidos deixem os cliques passarem normalmente para as janelas abaixo, sem empurrar a *exclusive zone*
- **Direita**: Pílula combinada de **microfone e volume** (`wpctl` / `pactl`, scroll ajusta volume, botão direito silencia, botão esquerdo abre cartão mixer com sliders interativos), pílula de **layout de teclado** clicável (IPC nativo do Hyprland, alterna layout ao clicar), ícone de **rede clicável** (abre cartão com interface, IPv4, barra de sinal Wi-Fi, selo VPN e tráfego RX/TX ao vivo) junto à pílula de bateria, pílula do **relógio clicável** (segundos/data opcionais, abre **cartão de calendário** interativo com data localizada e navegação entre meses) e **botão de energia** (menu Bloquear, Suspender, Encerrar sessão, Reiniciar e Desligar com confirmação em dois cliques)
- **Topo ou rodapé**: Defina `[bar] position = "bottom"` para ancorar a barra na borda inferior — todos os cartões expansíveis sobem automaticamente acima da barra
- **Animações refinadas**: Expansão com mola amortecida em todos os cartões, entrada escalonada do conteúdo, transições do gato (morph/salto), foco gradual da capa, *fade* no hover de cada botão e velocidade configurável

## Instalação (sem precisar instalar Rust)

1. Baixe o arquivo `astatine-x86_64-linux.tar.gz` na página de [Releases do GitHub](../../releases/latest).
2. Extraia o pacote e dê permissão de execução ao binário:
   ```bash
   tar -xzf astatine-x86_64-linux.tar.gz
   chmod +x astatine
   ```
3. Execute dentro da sua sessão Wayland/Hyprland:
   ```bash
   ./astatine
   ```

## Iniciar automaticamente e ativar blur no Hyprland

1. Mova o binário para uma pasta fixa (por exemplo `~/.local/bin`):
   ```bash
   mkdir -p ~/.local/bin
   mv astatine ~/.local/bin/astatine
   ```
2. Adicione as regras na configuração do Hyprland:

   **Hyprland 0.55+ (`~/.config/hypr/hyprland.lua` — veja `hyprland-example.lua`):**
   ```lua
   hl.on("hyprland.start", function()
       hl.exec_cmd("/home/SEU_USUARIO/.local/bin/astatine")
   end)

   hl.layer_rule({
       match = { namespace = "^astatine$" },
       blur = true,
       ignore_alpha = 0.25,
       no_anim = true,
   })
   ```

   **Hyprland `hyprland.conf` (veja `hyprland-example.conf` também para a sintaxe em bloco do 0.53+):**
   ```ini
   exec-once = ~/.local/bin/astatine

   layerrule = blur, astatine
   layerrule = ignorealpha 0.25, astatine
   layerrule = noanim, astatine
   ```
3. Recarregue o Hyprland ou inicie uma nova sessão.

## Configuração

Na primeira execução, o Astatine cria automaticamente `~/.config/astatine/config.toml` (respeitando `$XDG_CONFIG_HOME`). Veja [`config.example.toml`](config.example.toml) para o modelo completo comentado. Ao salvar o arquivo, cores, margens, módulos, modo de expansão e animações são atualizados ao vivo (*hot-reload*) sem reiniciar a barra.

```toml
# Temas prontos: "gold", "tokyo-night", "catppuccin", "rose-pine", "nord", "emerald", "crimson"
theme = "gold"

[colors]
# Sobrescritas opcionais (#RGB, #RGBA, #RRGGBB ou #RRGGBBAA)
# accent = "#D4AF37"
# background = "#121212AA"
# pill = "#202024DA"
# text = "#F2F2F2"
# muted = "#9B9BA6"
# danger = "#E54B4B"
# warning = "#E8AD44"
# vpn = "#78D2E1"

[bar]
position = "top"           # "top" ou "bottom"
margin_top = 6             # 0..=48
margin_sides = 10          # 0..=64
radius = 12                # 0..=17

[modules]
cat = true
launcher = true
metrics = true
workspaces = true
weather = true
island = true
mic = true
keyboard = true
network = true
audio = true
battery = true
clock = true
power = true

[metrics]
show_temp = false

[island]
expand = "hover"           # "hover", "click", "always" ou "never"
album_art = true
show_progress = true
show_time = true

[clock]
show_seconds = false
show_date = false
locale = "auto"            # "auto", "pt-br" ou "en"

[weather]
location = ""              # Vazio = detectar por IP, ou ex.: "Curitiba"
unit = "c"                 # "c" ou "f"
refresh_minutes = 15       # 5..=120

[animations]
enabled = true
speed = 1.0                # 0.25..=3.0
```

## Como publicar uma nova Release (mantenedores)

Ao enviar uma tag começando com `v` (`v*`), o GitHub Actions roda os testes automaticamente, compila o binário `x86_64-unknown-linux-gnu` e anexa `astatine-x86_64-linux.tar.gz` em **Releases**:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Compilar a partir do código-fonte

Requer Linux com `cargo`, `pkg-config` e `libdbus-1-dev` (para integração de mídia MPRIS):

```bash
cargo test
cargo build --release
```

## Agradecimentos

Um agradecimento especial a [@mateusbrt22-tech](https://github.com/mateusbrt22-tech) por ter sido o testador beta e ajudado com feedbacks!

## Licença

MIT — veja [LICENSE](LICENSE). A fonte embutida `Poppins-Regular` é licenciada sob a [SIL Open Font License 1.1](assets/OFL.txt).

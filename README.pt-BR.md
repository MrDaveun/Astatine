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
  <img src="assets/preview-v0.1.0-beta.3.gif" alt="Prévia animada do Astatine (v0.1.0-beta.3)" width="100%" />
  <br />
  <sub>Prévia animada da tag <code>v0.1.0-beta.3</code> (layout compacto em pílulas, workspaces do Hyprland e animações da ilha)</sub>
</p>

<p align="center">
  <img src="assets/preview-v0.1.0-beta.3.png" alt="Prévia estática do Astatine (v0.1.0-beta.3)" width="100%" />
  <br />
  <sub>Prévia estática da tag <code>v0.1.0-beta.3</code> (todos os estados do gato, ilha, workspaces e bateria)</sub>
</p>

<details>
  <summary>Prévia anterior (<code>v0.1.0-beta.2</code>)</summary>
  <p align="center">
    <img src="assets/preview-v0.1.0-beta.2.png" alt="Prévia do Astatine (v0.1.0-beta.2)" width="100%" />
  </p>
</details>

## Recursos

- **Esquerda**: Gato animado fora das pílulas, pílula unificada `CPU xx% | RAM xx%` e pílula de workspaces do Hyprland clicáveis (com indicador dourado deslizante)
- **Centro**: Pílula compacta e animada da ilha multitarefas (expande/recolhe suavemente ao surgir ou sumir mídia, desliza/fade ao trocar de faixa, controles MPRIS clicáveis, tempo e barra de progresso; preparada para futuros modos como pesquisa)
- **Direita**: Pílula de bateria (oculta automaticamente em desktops, com raio ao carregar e alerta vermelho em bateria baixa) ao lado da pílula do relógio (`HH:MM`)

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

   -- A sintaxe pode variar conforme a versão do Hyprland — confira a sua!
   hl.layer_rule({
       match = { namespace = "astatine" },
       blur = true,
       ignore_alpha = 0.3,
   })
   ```

   **Hyprland legado (`~/.config/hypr/hyprland.conf` — veja `hyprland-example.conf`):**
   ```ini
   exec-once = ~/.local/bin/astatine

   # A sintaxe depende da versão do Hyprland — confira a sua!
   layerrule = blur, astatine
   layerrule = ignorealpha 0.3, astatine
   ```
3. Recarregue o Hyprland ou inicie uma nova sessão.

## Como publicar uma nova Release (mantenedores)

Ao enviar uma tag começando com `v` (`v*`), o GitHub Actions roda os testes automaticamente, compila o binário `x86_64-unknown-linux-gnu` e anexa `astatine-x86_64-linux.tar.gz` em **Releases**:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Compilar a partir do código-fonte

Requer Linux com `cargo`, `pkg-config` e `libdbus-1-dev` (usado pelo módulo `music` em `src/data/`, ainda não ativado na barra):

```bash
cargo test
cargo build --release
```

## Licença

MIT — veja [LICENSE](LICENSE). A fonte embutida `Poppins-Regular` é licenciada sob a SIL Open Font License 1.1.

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
  <img src="assets/preview.png" alt="Prévia do Astatine" width="100%" />
</p>

## Recursos

- **Esquerda**: Gato animado que reage à carga de CPU (`Sleeping`, `Awake`, `Walking`, `Agitated`) ao lado das métricas `CPU xx%` e `RAM xx%`
- **Centro**: Ilha multitarefas (atualmente com player de música MPRIS, controles anterior / play-pause / próximo, título/artista, tempo e barra de progresso; preparada para futuros modos como pesquisa)
- **Direita**: Relógio local (`HH:MM`)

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
2. Abra o arquivo `~/.config/hypr/hyprland.conf` e adicione as linhas de `hyprland-example.conf`:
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

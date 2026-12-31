# Contributing · Como contribuir

[English](#feedback) · [Português do Brasil](#sugestões-e-erros)

## Feedback

[Lucianum (@lucianumm)](https://github.com/lucianumm) maintains AgentSweep and reviews all changes. Use [Issues](https://github.com/lucianumm/AgentSweep/issues) for suggestions or reproducible bugs. Include your AgentSweep version and system, the steps, expected behavior and actual result. A synthetic example is especially helpful for items with the wrong project or type. Report security issues through the [private channel](SECURITY.md#private-reporting).

## Sugestões e erros

[Lucianum (@lucianumm)](https://github.com/lucianumm) mantém o AgentSweep e revisa todas as alterações. Use [Issues](https://github.com/lucianumm/AgentSweep/issues) para sugestões e erros reproduzíveis. Informe a versão do AgentSweep e o sistema, os passos, o comportamento esperado e o resultado observado. Um exemplo fictício ajuda a reproduzir itens com projeto ou tipo errado. Use o [canal privado](SECURITY.md#relato-privado) para falhas de segurança.

## Development · Desenvolvimento

`rust-toolchain.toml` selects the Rust version. Packaging needs Python 3.11 or newer.

O arquivo `rust-toolchain.toml` define a versão do Rust. Os pacotes precisam do Python 3.11 ou superior.

- **Windows:** MSVC C++ Build Tools, Windows SDK, WebView2.
- **Ubuntu, Debian:** `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev xvfb`

| Folder · Pasta | What it holds · O que contém |
| --- | --- |
| `crates/engine` | Agent catalog, scan, quarantine and texts · Catálogo de agentes, análise, quarentena e textos |
| `crates/cli` | Command line and MCP server · Linha de comando e servidor MCP |
| `crates/desktop` | Window for Windows and Linux · Janela para Windows e Linux |
| `packaging` | Packages, synthetic profile and window test · Pacotes, perfil fictício e teste da janela |

```bash
cargo fmt --all -- --check
```

```bash
cargo clippy --workspace --all-targets --locked -- -D warnings
```

```bash
cargo test --workspace --locked
```

```bash
cargo build -p desktop -p cli && xvfb-run -a python3 packaging/test_desktop.py
```

To try the app without touching your files, create a synthetic profile and point `AGENTSWEEP_HOME` at it.

Para testar o aplicativo sem tocar nos seus arquivos, crie um perfil fictício e aponte `AGENTSWEEP_HOME` para ele.

```bash
python3 packaging/demo_home.py /tmp/demo && AGENTSWEEP_HOME=/tmp/demo cargo run -p desktop
```

## Adding an agent · Incluir um agente

1. Add its name to `AGENTS` and its folders to `crates/engine/src/agents.rs`. List only paths you confirmed in the source or documentation of the agent.
2. Never list credentials, settings, memory or shared databases. Add them to `private_and_working_files_are_never_listed`.
3. Add its layout to `each_client_layout_gives_project_and_task` and to [the coverage page](docs/COVERAGE.md).
4. Update both languages in `crates/engine/src/strings.json`.

Em português: inclua o nome e as pastas em `agents.rs`, sempre confirmados no código ou na documentação do agente. Nunca liste credenciais, configurações, memórias ou bancos compartilhados. Acrescente os dois testes, a página de cobertura e os textos nos dois idiomas.

## Release · Lançamento

Update the version in `Cargo.toml`, both READMEs (badge) and `CHANGELOG.md`, merge into `main` and push the tag `v<version>`. The workflow repeats every check and prepares a draft with the Windows and Linux packages. Publishing stays manual. To sign the Windows programs, set `AGENTSWEEP_SIGN` to a script of your signing service before `build.ps1`.

Atualize a versão no `Cargo.toml`, nos dois READMEs (selo) e no `CHANGELOG.md`, integre à `main` e envie a tag `v<versão>`. O fluxo repete as verificações e prepara um rascunho com os pacotes para Windows e Linux. A publicação é manual.

Keep credentials, personal paths, binaries and real conversations out of commits. · Mantenha credenciais, caminhos pessoais, executáveis e conversas reais fora dos commits.

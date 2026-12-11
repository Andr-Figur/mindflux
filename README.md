# MindFlux 2.0

**Espaço pessoal local-first de mapas mentais, páginas Markdown por nó e camada de execução, construído em Rust com Tauri 2.**

O MindFlux 2.0 armazena cada mapa como **arquivos reais em disco** (`mapa.json`, `mapa.md`, `paginas/*.md` e `imagens/*.png`), em vez de prender seus dados no navegador. Assim, tudo sincroniza nativamente pelo Google Drive (ou Syncthing/Git), funciona offline e pode ser lido por humanos e por agentes de IA.

**[Baixar instaladores (GitHub Releases)](https://github.com/Andr-Figur/mindflux/releases)**

---

## Capturas de tela

### Canvas escuro + Página Markdown em modo dividido
![MindFlux 2.0 - Tema escuro e página Markdown](docs/screenshots/canvas-dark.png)

### Tema claro
![MindFlux 2.0 - Tema claro](docs/screenshots/canvas-light.png)

### Kanban Global (conectado aos mesmos arquivos dos mapas)
![MindFlux 2.0 - Kanban Global](docs/screenshots/kanban-dark.png)

---

## Plataformas suportadas

Os instaladores são compilados automaticamente via GitHub Actions a cada tag `v*` e publicados na [página de Releases](https://github.com/Andr-Figur/mindflux/releases):

| Sistema operacional | Formatos disponíveis | Observação |
|---|---|---|
| **Windows** (10/11) | `.exe` (NSIS) e `.msi` | Usa WebView2 nativo; sugere `G:\Meu Drive\MindFlux` quando o Google Drive para computador está montado |
| **macOS** (11+, Intel e Apple Silicon) | `.dmg` (Universal) | Detecta `~/Library/CloudStorage/GoogleDrive-*/Meu Drive/MindFlux` ou escolha manual; na 1a abertura use clique direito > Abrir (ou `xattr -cr /Applications/MindFlux.app`) |
| **Linux** | `.AppImage` e `.deb` | Escolha manual da pasta de dados |
| **Android** (ARM64) | `.apk` | Modo mobile responsivo com gestos de toque; sincroniza com `Meu Drive/MindFlux` via DriveSync/FolderSync apontado para `Documents/MindFlux` |

---

## Integração com o Blue (Grok Bot)

O **Blue** é um agente de IA do **Grok Bot** que atua como orquestrador e parceiro de planejamento. Como ele tem acesso ao Google Drive, a colaboração acontece direto pelos arquivos da pasta sincronizada, sem servidor intermediário:

1. **Leitura direta:** a cada salvamento, o MindFlux regenera `mapa.md`, `indice.json` e `execucao.json`. O Blue lê esses arquivos pelo Google Drive para acompanhar projetos, objetivos, tarefas atrasadas e próximos passos.
2. **Propostas seguras (`propostas/`):** quando você pede ao Blue para desenhar uma arquitetura ou fluxo, ele grava o mapa em `propostas/<slug>/`. O MindFlux detecta a proposta automaticamente e permite **Aceitar como novo mapa**, **Juntar a um mapa existente** ou **Descartar**. Nada entra nos seus mapas sem sua confirmação.
3. **Proteção contra conflitos externos:** antes de salvar um `mapa.json`, o aplicativo verifica a data de modificação no disco. Se outro agente alterou o arquivo via Google Drive, o MindFlux não sobrescreve: ele avisa e oferece **Mesclar**, **Recarregar do disco** ou **Sobrescrever**.

---

## Stack e arquitetura

| Camada | Tecnologia | Papel |
|---|---|---|
| **Core desktop e I/O** | Rust (`rust-version = 1.92`) + Tauri 2 | Persistência segura (`ReplaceFileW` / `.bak` + retry para DriveFS), parser v3/v4, gerador de Markdown/Mermaid/ICS e busca global |
| **Abstração de storage** | Trait `StorageBackend` (`src-tauri/src/storage.rs`) | Isola todo acesso a arquivos atrás de uma interface única, pronta para receber uma implementação via API do Google Drive em futuros apps Android/iOS |
| **Interface** | TypeScript + Vite | Canvas fluido, editor de texto rico por seleção/parágrafo, tema escuro e claro, Kanban, Objetivos, Hoje & Semana e Revisão Semanal |
| **Markdown seguro** | `marked` + `DOMPurify` | Prévia de páginas `.md` com sanitização HTML e CSP restritiva no WebView |
| **CI / Releases** | GitHub Actions (`tauri-apps/tauri-action`) | Build automático para Windows, macOS Universal e Linux em toda tag `v*` |

```mermaid
flowchart LR
  UI["Frontend TypeScript + Vite<br/>(Canvas, Rich Text, Markdown, Kanban, Objetivos)"]
  IPC["Tauri 2 IPC (invoke)"]
  SVC["WorkspaceService (Rust)"]
  TRAIT["trait StorageBackend"]
  FS["LocalFsStorage (Desktop / Google Drive)"]
  FUTURE["GoogleDriveApiStorage (futuro mobile)"]

  UI <--> IPC <--> SVC <--> TRAIT
  TRAIT --> FS
  TRAIT -.-> FUTURE
```

---

## Principais recursos

- **Canvas e edição de texto avançada:**
  - Caixinhas no estilo Google Keep (proporção máxima 3:4 com `…` e rolagem interna ao focar).
  - Formatação **apenas no trecho selecionado** (ou na caixa inteira): fontes livres Linux/Web + sistema, tamanho (`8` a `72` e botões `A-` / `A+`), negrito, itálico, sublinhado, cor da letra e marca-texto.
  - **Alinhamento independente por parágrafo** dentro da mesma caixa (esquerda, centralizado, direita e justificado), com `Enter` criando novo parágrafo.
  - Corretor ortográfico com alternância rápida entre **PT-BR**, **EN** e **ES**.
  - Tema escuro e tema claro.
  - `Print Screen` + `Ctrl+V` salva imagens como arquivos reais em `imagens/<id>.png`.
  - Botão direito no vazio cria nó já ligado ao mais próximo; **Organizar** monta árvore da esquerda para a direita sem sobreposição.
- **Páginas Markdown e semântica:**
  - Status (`ideia`, `duvida`, `decidido`, `fazendo`, `feito`, `fora`), etiquetas (`tags`), links clicáveis entre mapas (`<slug>/<id>`) e página `paginas/<id>.md` com frontmatter YAML sincronizado ao `mapa.json`.
- **Índice global, busca e inbox:**
  - `indice.json` automático, busca global (`Ctrl+K`) em mapas e páginas `.md`, e captura rápida em `inbox.md` (`Ctrl+Shift+I`).
- **Camada de execução ("Da ideia à vida"):**
  - Campos `kind` (`ideia`, `objetivo`, `projeto`, `tarefa`), `area`, `due`, `start`, `next`, `priority`, `progress` (gravado no `mapa.json` e no `execucao.json`) e `doneAt`.
  - Mapa especial `mapas/vida/` + telas de **Objetivos**, **Kanban Global**, **Hoje & Semana** (com export `.ics` em UTC) e **Revisão Semanal** (`revisoes/AAAA-MM-DD.md`).

---

## Estrutura da pasta de dados

```text
MindFlux/
├── inbox.md                  # Captura rápida (uma ideia por linha com data)
├── indice.json               # Índice global de mapas, tags e contagem de status
├── execucao.json             # Resumo diário/semanal (atrasadas, hoje, objetivos)
├── mapas/
│   ├── vida/                 # Objetivos por área da vida ligados aos projetos
│   └── <slug-do-mapa>/
│       ├── mapa.json         # Schema v4 (importa JSON v3 extraindo base64)
│       ├── mapa.md           # Gerado a cada salvamento para leitura humana e do Blue
│       ├── paginas/
│       │   └── <id>.md       # Página Markdown da caixa com frontmatter YAML
│       └── imagens/
│           └── <id>.png      # Imagens reais em disco
├── propostas/                # Propostas geradas pelo Blue aguardando revisão
└── revisoes/
    └── AAAA-MM-DD.md         # Resumos das revisões semanais
```

---

## Como rodar localmente

### Pré-requisitos
- [Rust](https://www.rust-lang.org/tools/install) `1.92+`
- [Node.js](https://nodejs.org/) `20+`
- Dependências do WebView do sistema (no Windows 10/11 o WebView2 já vem instalado; no Linux instale `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev` e `patchelf`)

### Desenvolvimento e testes
```bash
npm install
npm run tauri:dev
```

```bash
# Testes do core em Rust
cd src-tauri && cargo test

# Verificação de tipos e build do frontend
npm run build

# Build dos instaladores da plataforma atual
npm run tauri:build
```

---

## Atalhos principais

| Atalho | Ação |
|---|---|
| `Ctrl+K` | Busca global (mapas, caixas, tags e páginas `.md`) |
| `Ctrl+O` | Biblioteca de mapas |
| `Ctrl+Shift+I` | Abrir Inbox rápido (`inbox.md`) |
| `Ctrl+E` | Abrir página Markdown e propriedades da caixa selecionada |
| `Ctrl+N` / `Ctrl+L` / `Ctrl+D` | Ferramentas Novo Nó / Ligar / Desligar |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+U` | Negrito / Itálico / Sublinhado |
| `Enter` / `Esc` ou `Ctrl+Enter` | Novo parágrafo dentro da caixa / finalizar edição |
| `Print Screen` + `Ctrl+V` | Colar imagem na caixa selecionada (salva em `imagens/`) |
| Botão direito no vazio | Criar caixa já ligada à mais próxima |
| `Espaço` + arrastar | Mover o canvas (pan) |
| Roda do mouse | Zoom (ou rolar texto quando a caixa focada tiver overflow) |

---

## Licença

MIT (veja [LICENSE](LICENSE)).

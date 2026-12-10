# MindFlux 2.0

**Espaço pessoal local-first de mapas mentais, páginas Markdown por nó e camada de execução — construído em Rust + Tauri 2.**

O MindFlux 2.0 tira seus mapas mentais do `localStorage` do navegador e os transforma em **arquivos reais em disco** (JSON + Markdown + PNG), sincronizáveis via Google Drive / Syncthing / Git e prontos para leitura e colaboração com agentes de IA.

---

## Principais Recursos

### 🗺 Canvas & Editor de Texto
- **Janela desktop nativa independente** (`Tauri 2` + `WebView2`, sem ocupar aba de navegador, sem servidor local e sem login artificial).
- **Tema escuro e tema claro** alternáveis com um clique.
- **Caixinhas estilo Google Keep (proporção máxima 3:4)** com `…` automático e rolagem interna ao focar.
- **Formatação rica por trecho selecionado** (ou na caixa inteira):
  - Fontes livres Linux/Web (DM Sans, Inter, Noto Sans/Serif, Ubuntu, Carlito, Caladea, Merriweather, JetBrains Mono, Liberation…) + fontes de sistema.
  - Tamanho da fonte (`8`–`72` + botões `A−` / `A+`), **negrito**, *itálico*, <u>sublinhado</u>, cor do texto e marca-texto.
  - **Alinhamento:** esquerda, centralizado, direita e **justificado**.
- **Corretor ortográfico** com alternância rápida entre **PT-BR**, **EN** e **ES**.
- **Print Screen + `Ctrl+V`** salva imagens diretamente como arquivos reais em `imagens/<id>.png` (sem base64 no JSON).
- **Botão direito no vazio** cria uma caixa já conectada à mais próxima; **Organizar** monta o layout em árvore L→R sem sobreposição.

### 📄 Páginas Markdown, Status, Etiquetas e Links entre Mapas
- Cada caixa possui **status** (`ideia`, `duvida`, `decidido`, `fazendo`, `feito`, `fora`), **etiquetas (`tags`)**, **links clicáveis entre mapas** (`<slug>/<id>`) e uma **página interna em Markdown** (`paginas/<id>.md`) com frontmatter YAML sincronizado automaticamente ao `mapa.json`.
- Editor Markdown integrado com modos **Editar / Dividido / Prévia**.

### 🔍 Índice Global, Busca, Inbox e Propostas de IA
- **`mapa.md` gerado automaticamente a cada salvamento** com árvore de fluxo, status, tags, relações, links entre mapas, diagrama Mermaid e resumo das páginas.
- **`indice.json`** atualizado a cada gravação com inventário e contagem de status de todos os mapas.
- **Busca global (`Ctrl+K`)** em títulos, caixas, etiquetas e conteúdo completo das páginas `.md`.
- **Inbox rápido (`Ctrl+Shift+I`)** gravando em `inbox.md` e enviando ideias com 1 clique para o mapa ativo.
- **Revisão de propostas (`propostas/`)**: mapas gerados por um agente externo aparecem para você **Aceitar como novo mapa**, **Juntar a um mapa existente** ou **Descartar**.

### 🎯 Da Ideia à Vida (Camada de Execução)
- Campos de execução nas próprias caixas: `kind` (`ideia`, `objetivo`, `projeto`, `tarefa`), `area`, `due`, `start`, `next` (★ próximo passo), `priority` (P1–P3), `progress` calculado automaticamente pelas tarefas ligadas e `doneAt`.
- **Mapa especial `mapas/vida/`** para objetivos anuais por área da vida ligados aos mapas de projeto.
- **4 telas de execução lendo os mesmos arquivos:**
  1. **Objetivos** (progresso automático + destaque para objetivos sem próximo passo)
  2. **Kanban Global** (arrastar e soltar entre colunas com filtro por área, mapa, tipo e tag)
  3. **Hoje & Semana** (atrasadas no topo, hoje, próximos passos, próximos 7 dias + **export `.ics`** para Google Calendar)
  4. **Revisão Semanal** (roteiro em 4 passos gerando `revisoes/AAAA-MM-DD.md`)
- **`execucao.json`** gerado na raiz da pasta para leitura automática por assistentes/lembretes.

---

## Estrutura de Arquivos Gerada na Pasta de Dados

```text
MindFlux/
├── inbox.md                  # Captura rápida (uma ideia por linha com data)
├── indice.json               # Índice global de mapas, tags e contagem de status
├── execucao.json             # Resumo diário/semanal (atrasadas, hoje, objetivos)
├── mapas/
│   ├── vida/                 # Mapa especial de objetivos por área da vida
│   └── <slug-do-mapa>/
│       ├── mapa.json         # Schema v4 (compatível com importação v3)
│       ├── mapa.md           # Gerado automaticamente a cada salvamento
│       ├── paginas/
│       │   └── <id>.md       # Página Markdown da caixa com frontmatter YAML
│       └── imagens/
│           └── <id>.png      # Imagens reais em disco (sem base64)
├── propostas/                # Propostas externas aguardando sua revisão
└── revisoes/
    └── AAAA-MM-DD.md         # Resumos das revisões semanais
```

---

## Arquitetura

```mermaid
flowchart LR
  UI["Frontend TypeScript + Vite<br/>(Canvas, Rich Text, Markdown, Kanban, Objetivos)"]
  IPC["Tauri 2 IPC (invoke)"]
  CORE["Core em Rust (src-tauri)"]
  FS["Pasta de Dados Local / Google Drive<br/>(escrita atômica com retry para DriveFS)"]

  UI <--> IPC <--> CORE <--> FS
```

- **Backend (`src-tauri/src/`):** 100% Rust (`workspace.rs`, `markdown.rs`, `fs_utils.rs`, `models.rs`, `commands.rs`), com escrita atômica + retry pensado para o Google Drive para computador (`DriveFS`), migração automática de JSON v3 (extraindo imagens base64 para PNG/JPG) e testes unitários em Rust.
- **Frontend (`src/`):** TypeScript modular + Vite, leve (~52 kB gzip), sem frameworks pesados, preservando fluidez de canvas e edição de texto nativa no WebView2.

---

## Como Rodar e Compilar

### Pré-requisitos
- [Rust](https://www.rust-lang.org/tools/install) (toolchain stable)
- [Node.js](https://nodejs.org/) 20+
- Windows 10/11 (WebView2 já incluso)

### Desenvolvimento
```bash
npm install
npm run tauri:dev
```

### Testes do Core em Rust
```bash
cd src-tauri
cargo test
```

### Gerar Binário Executável (`.exe`)
```bash
npm run build
npx tauri build --no-bundle
```
O executável portátil será gerado em `src-tauri/target/release/mindflux.exe`.

---

## Atalhos Principais

| Atalho | Ação |
|---|---|
| `Ctrl+K` | Busca global (mapas, caixas, tags e páginas `.md`) |
| `Ctrl+O` | Biblioteca de mapas |
| `Ctrl+Shift+I` | Abrir Inbox rápido (`inbox.md`) |
| `Ctrl+E` | Abrir página Markdown e propriedades da caixa selecionada |
| `Ctrl+N` / `Ctrl+L` / `Ctrl+D` | Ferramentas Novo Nó / Ligar / Desligar |
| `Ctrl+B` / `Ctrl+I` / `Ctrl+U` | Negrito / Itálico / Sublinhado |
| `Print Screen` + `Ctrl+V` | Colar imagem na caixa selecionada (salva em `imagens/`) |
| Botão direito no vazio | Criar caixa já ligada à mais próxima |
| `Espaço` + arrastar | Mover o canvas (pan) |
| Roda do mouse | Zoom (ou rolar texto quando a caixa focada tiver overflow) |

---

## Licença

MIT — veja [LICENSE](LICENSE).

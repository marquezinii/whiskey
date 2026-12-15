<p align="center">
  <img src=".github/assets/banner.png" alt="Whiskey" width="720">
</p>

<p align="center">
  <a href="https://github.com/marquezinii/whiskey/releases/latest"><img alt="Última versão" src="https://img.shields.io/github/v/release/marquezinii/whiskey?label=vers%C3%A3o&color=e8a03c"></a>
  <a href="https://github.com/marquezinii/whiskey/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/marquezinii/whiskey/total?color=e8a03c"></a>
  <a href="https://github.com/marquezinii/whiskey/actions/workflows/ci.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/marquezinii/whiskey/ci.yml?branch=dev&label=build"></a>
  <a href="LICENSE"><img alt="Licença: GPL-3.0-or-later" src="https://img.shields.io/badge/licen%C3%A7a-GPL--3.0--or--later-informational"></a>
  <img alt="Windows 10 e 11, 64 bits" src="https://img.shields.io/badge/plataforma-Windows%2010%20%7C%2011-informational">
</p>

<p align="center">
  <a href="https://github.com/marquezinii/whiskey/releases/latest"><b>Baixar</b></a>
  ·
  <a href="README.md">English</a>
  ·
  <a href="#começo-rápido">Começo rápido</a>
  ·
  <a href="#problemas-comuns">Problemas comuns</a>
  ·
  <a href="CONTRIBUTING.md">Contribuir</a>
  ·
  <a href="CREDITS.md">Créditos</a>
</p>

**O Whiskey roda um jogo do Xbox Series num PC com Windows, a partir de uma cópia do jogo que é
sua.** É uma camada de compatibilidade que leva os gráficos, o áudio, os controles e o
armazenamento do console para o Windows, com um launcher próprio que arruma tudo para você: um
instalador, um app nativo e leve em português e inglês, ajustes escolhidos para o seu PC, o seu
controle do jeito que é, e atualizações que chegam sozinhas.

> [!IMPORTANT]
> **Este repositório não contém nenhum arquivo, código ou recurso do jogo, e nunca vai
> conter.** Você precisa da sua própria cópia do jogo. O Whiskey é um projeto independente, sem
> vínculo nem aval da desenvolvedora ou da distribuidora do jogo, nem da Microsoft, Sony,
> NVIDIA, AMD ou Intel.

<p align="center">
  <img src=".github/assets/launcher-home-pt.png" alt="O launcher do Whiskey" width="820">
</p>

## Conteúdo

- [Destaques](#destaques)
- [Começo rápido](#começo-rápido)
- [Requisitos](#requisitos)
- [O launcher](#o-launcher)
- [No jogo](#no-jogo)
- [Controles](#controles)
- [Shaders e carregamento](#shaders-e-carregamento)
- [Perfis e PCs mais fracos](#perfis-e-pcs-mais-fracos)
- [Arquivos e pastas](#arquivos-e-pastas)
- [Problemas comuns](#problemas-comuns)
- [Privacidade e rede](#privacidade-e-rede)
- [Compilar a partir do código](#compilar-a-partir-do-código)
- [Projeto](#projeto)
- [Créditos e licença](#créditos-e-licença)

## Destaques

- **A imagem do console em primeiro lugar.** Fidelidade vem antes de FPS: o perfil Qualidade
  renderiza no tamanho que o próprio jogo usa no console, e tudo o que custa detalhe é uma
  escolha sua, nunca um padrão silencioso.
- **DLSS, FSR e geração de quadros**, Reflex, VSync e um limite feito para telas G-Sync e
  FreeSync. DLSS, Streamline e FSR vêm dos repositórios da própria NVIDIA e da AMD.
- **Aberturas curtas depois da primeira.** Os shaders traduzidos e os pipelines compilados ficam
  guardados, e as próximas aberturas só esperam pelos que você usa. Uma atualização que não
  mexe no tradutor de shaders mantém todas as traduções.
- **Painel de desempenho ao vivo (F9):** FPS e tempo de quadro, um gráfico contra o ritmo do
  jogo, 1% e 0,1% low, e medidores de GPU, CPU, memória de vídeo e RAM.
- **DualSense, DualSense Edge e DualShock 4** lidos diretamente, com os efeitos de gatilho
  adaptativo do próprio jogo, barra de luz, vibração, háptica e botões do PlayStation na tela.
- **Mods instalados com um clique** dos lançamentos dos próprios autores, conferidos pelos
  checksums do GitHub e mantidos atualizados.
- **Relatórios de falha que ajudam.** Uma falha registra o que a camada estava fazendo, e cada
  sessão deixa uma linha com o resumo dos tempos de quadro, para comparar duas versões no mesmo
  PC.
- **Leve de propósito.** O launcher é um app nativo do Windows, sem web view e sem serviço em
  segundo plano; nada dele roda enquanto você joga.

## Começo rápido

1. Baixe o **`Whiskey-Setup-<versão>.exe`** da
   [última versão](https://github.com/marquezinii/whiskey/releases/latest) e execute. Não precisa
   de administrador. Escolha uma pasta num SSD com uns 10 GB livres para os caches.
2. Abra o **Whiskey**. Ele acha o seu jogo, lê o seu PC e escolhe um perfil, oferece baixar
   DLSS, Streamline e FSR e, numa placa NVIDIA, gravar o único ajuste de driver de que o jogo
   precisa.
3. Aperte **JOGAR**.

A **primeira abertura** prepara os shaders do jogo antes de o menu aceitar comandos, o que leva
de 15 a 30 minutos; o progresso aparece no alto da tela. **As próximas** levam menos de um
minuto.

<details>
<summary>Outras formas de instalar</summary>

- **Sem instalador:** o `whiskey-v<versão>-windows-x64.zip` da mesma versão descompacta em
  qualquer lugar; abra o `Whiskey.exe`.
- **Vindo de outro launcher ou de uma instalação anterior:** em *Saves* você traz os saves de
  outro launcher, ou tudo de uma instalação anterior do Whiskey ou do Yotikz (opções, saves,
  teclas, bibliotecas e caches).
- **Conferindo um download:** cada versão lista o SHA-256 dos seus arquivos, com um arquivo
  `.sha256` ao lado de cada um.

</details>

## Requisitos

| | Mínimo | Recomendado |
| --- | --- | --- |
| Sistema | Windows 10, 64 bits | Windows 11 |
| Processador | x86-64 com AVX2 (a maioria de 2013 em diante) | mais núcleos ajudam em cenas cheias |
| Vídeo | DirectX 12, 8 GB de memória de vídeo | 12 GB ou mais; uma NVIDIA RTX para o DLSS (RTX 40 ou 50 para a geração de quadros dele) |
| Memória | 16 GB | 32 GB |
| Armazenamento | SSD, uns 10 GB livres para os caches | SSD NVMe |
| Jogo | a sua própria cópia | |

O launcher confere o processador e o driver de vídeo; *Sistema* mostra a versão do driver e onde
baixar a mais nova. Feche outros programas enquanto joga: só o jogo usa de 6 a 8 GB de memória.

## O launcher

Um app nativo do Windows: sem web view, sem serviço em segundo plano, nada rodando enquanto você
joga além do jogo.

| Página | O que tem |
| --- | --- |
| **Início** | JOGAR, as opções rápidas embaixo (tamanho, FPS, exibição, perfil), quanto tempo você jogou, e o que este PC ainda precisa |
| **Gráficos** | Perfis para o seu PC; resolução de saída (ultrawide também); tela cheia ou janela; limite de FPS; VSync; um limite para G-Sync e FreeSync; upscaler, modo e nitidez; geração de quadros; Reflex; o modelo do DLSS; ray tracing; orçamento, nitidez e filtragem anisotrópica das texturas; matemática dos shaders; prioridade do jogo; o painel de desempenho |
| **Jogo** | Vídeo de introdução, o que o launcher faz quando o jogo abre, um atalho na área de trabalho que joga sem a janela (`Whiskey.exe --play`), a pasta do jogo, complementos que você tem, mouse e teclado com as teclas |
| **Controle** | Os controles conectados agora, os símbolos dos botões no jogo (Xbox ou PlayStation), os gatilhos adaptativos do DualSense, a força deles, háptica e touchpad |
| **Mods** | Kerosene, Menyoo DX12, Leonida Undead, Spotify Radio e SumoNoir Achievements instalados com um clique e mantidos atualizados; as páginas dos mods que têm instalador próprio; um interruptor para jogar sem nenhum |
| **Saves** | Traga saves de outro launcher, ou tudo de uma instalação anterior; faça cópia com um clique |
| **Sistema** | Sua placa de vídeo e o driver, uma verificação da instalação, as bibliotecas, as versões do Whiskey (atualizar, ou voltar a qualquer uma anterior), idioma, imagem de fundo, logs e caches |
| **Ajuda** | Relatar um problema, a comunidade, e um pacote de suporte (o último log, as opções e as peças do PC num zip, sem o seu nome) |

## No jogo

| Tecla | O que faz |
| --- | --- |
| **F9** | O painel de desempenho: compacto, depois detalhado, depois escondido |
| **F10** | O menu de ajustes do Whiskey por cima do jogo |
| **Alt+Enter** | Tela cheia ou janela |

O painel **compacto** foi feito para ficar ligado enquanto você joga: FPS e tempo de quadro, um
gráfico dos últimos quadros contra uma linha tracejada no ritmo do jogo (travadas em âmbar), os
1% e 0,1% mais lentos do último minuto, e medidores de GPU, processador, memória de vídeo e
memória do PC. O **detalhado** acrescenta os números da sessão inteira, o quadro mais longo, os
pipelines feitos e a memória de vídeo por quem a ocupa.

## Controles

- **Controles de Xbox** funcionam como são, com a vibração dos gatilhos.
- **DualSense, DualSense Edge e DualShock 4** são lidos diretamente, por cabo ou Bluetooth, sem
  outro programa: os efeitos de PS5 do próprio jogo nos gatilhos adaptativos, a barra de luz, a
  vibração do PS5, a háptica nos atuadores do controle (por USB), o touchpad, e os símbolos do
  PlayStation nos botões que o jogo mostra.
- **Mouse e teclado** jogam como um controle, com mira 1:1; as teclas ficam em `bindings.ini`.

## Shaders e carregamento

O jogo cria uns 100 mil pipelines enquanto carrega. Cada um precisa dos seus shaders traduzidos
do código do console e depois compilados pelo driver de vídeo; feito durante o jogo, isso seria
uma travada a cada cena nova. O Whiskey faz esse trabalho antes e guarda:

- **Primeira abertura:** tudo é preparado enquanto o menu aparece, com o progresso no alto.
- **Próximas aberturas:** só os pipelines que você já usou são esperados; o resto compila ao
  lado do jogo, em um quarto do processador, abaixo da prioridade normal.
- **Atualizações:** um Whiskey novo que não mexe no tradutor de shaders mantém todas as
  traduções, e só os pipelines cujo código mudou de fato são compilados de novo. Um driver de
  vídeo novo compila de novo o que ele não aceita mais.
- **Disco cheio** não custa mais desenhos: uma tradução que não pode ser gravada é usada mesmo
  assim.

Como funciona, e cada caso que um jogador encontra:
[docs/shader-pipeline-cache.md](docs/shader-pipeline-cache.md) (em inglês). Apagar a pasta
`cache` é sempre seguro: a próxima abertura vira uma primeira abertura de novo.

## Perfis e PCs mais fracos

O launcher escolhe um perfil pela sua placa de vídeo e memória, e você pode trocar quando
quiser:

| Perfil | Para | O que o jogo vê |
| --- | --- | --- |
| **Qualidade** | mais de 9 GB de memória de vídeo e 20 GB de RAM | um Series X, no tamanho e nos ajustes dele, renderizado no tamanho do console antes do upscaler |
| **Como o Series S** | mais de 9 GB de memória de vídeo com 16 GB de RAM | um Series S em 1920x1080 e 30 FPS, desenhado como esse console desenha: as texturas, as sombras e os espelhos dele, renderizado no tamanho dele antes do upscaler |
| **Equilibrado** | placas de 8 GB com 16 GB de RAM ou mais | um Series S em 1920x1080 e 30 FPS, com texturas, sombras e espelhos mais baixos |
| **Leve** | menos de 7 GB de memória de vídeo ou 15 GB de RAM | um Series S em 1664x936 e 30 FPS, com matemática de shaders mais rápida |

O que mais libera com a menor mudança na imagem, testado numa RTX 4060 8 GB:

| Onde | Ajuste | O que faz |
| --- | --- | --- |
| Gráficos | Console: Series S | menos memória para tudo |
| Gráficos | Limite de FPS: 30 | o ritmo do próprio jogo; mais estável que correr atrás de 60 |
| Gráficos | Resolução: 1664x936 ou 1280x720 | menos trabalho para a placa, imagem mais suave |
| Gráficos | Orçamento de texturas: 2500 MB | mantém uma placa de 6 a 8 GB dentro do orçamento |
| Gráficos | Geração de quadros: desligada abaixo de 30 FPS | abaixo disso, os quadros gerados borram as bordas e pesam no processador |
| Gráficos | Modo do upscaler: desempenho | ultra desempenho é mais suave ainda |
| Gráficos | Matemática rápida dos shaders: ligada | menos trabalho para a placa nos desenhos mais pesados |
| F10, Untested | Small object cull size: 2 (4 num processador lento) | objetos pequenos e longe não são desenhados |
| F10, Untested | Particle shadows: off | quase não se vê |

Se o jogo está lento enquanto a placa de vídeo está longe de ocupada (o medidor de GPU do F9),
o limite é o processador: feche outros programas, mantenha o limite de 30 e a geração de quadros
desligada, e tente *Prioridade do jogo: Alta*.

## Arquivos e pastas

Ao lado do `Whiskey.exe`:

| | |
| --- | --- |
| `options.ini` | com o que o launcher abre o jogo, cada opção explicada nele |
| `bindings.ini` | as teclas do mouse e teclado |
| `logs\play.log` | o log da última sessão; cada parada de 250 ms ou mais é uma linha `hitch:` com a causa |
| `data\` | seus saves e os ajustes do jogo; junto deles, o `crashes.log` (o que aconteceu numa falha, com o estado da camada naquele momento) e o `runs.log` (uma linha por sessão: quadros, FPS médio, 1% e 0,1% low, quadro mais longo, travadas) |
| `cache\` | shaders traduzidos, pipelines compilados e dados do jogo descomprimidos |
| `mods\` | os mods |

## Problemas comuns

<details>
<summary><b>A primeira abertura demora muito</b></summary>

São os shaders sendo preparados, uma vez só; o progresso aparece no alto da tela. Deixe o jogo e
o Whiskey num SSD. As próximas aberturas levam menos de um minuto.
</details>

<details>
<summary><b>Meu DualSense ou DualShock não aparece</b></summary>

Feche o Steam Input e o DS4Windows: eles pegam o controle e escondem do jogo. A página
*Controle* lista os controles que o Whiskey enxerga.
</details>

<details>
<summary><b>As texturas parecem borradas, ou o jogo está lento</b></summary>

Abra o painel do F9. Se a **VRAM** está perto do orçamento, baixe o orçamento de texturas ou use
um perfil mais leve; se a **GPU** está alta, baixe a resolução ou o modo do upscaler; se a
**GPU** está baixa com o FPS baixo, o limite é o processador (veja
[Perfis e PCs mais fracos](#perfis-e-pcs-mais-fracos)).
</details>

<details>
<summary><b>O jogo fechou sozinho</b></summary>

*Ajuda*, *Pacote de suporte* junta o último log, as opções e as peças do PC num zip, sem o seu
nome. Anexe numa [issue](https://github.com/marquezinii/whiskey/issues/new/choose) dizendo o que
você estava fazendo, e o `crashes.log` da pasta `data` se houver um.
</details>

<details>
<summary><b>O Windows avisa sobre o instalador</b></summary>

Os arquivos não são assinados com um certificado pago, então o Windows nunca os viu. Confira o
SHA-256 que a versão lista, e escolha *Mais informações*, *Executar assim mesmo*.
</details>

## Privacidade e rede

O Whiskey não envia nada sobre você para lugar nenhum: não há telemetria nem conta. O launcher
só se conecta a:

- **GitHub**, para as versões do próprio Whiskey (atualizações e versões anteriores) e para as
  dos mods que você instala, cada uma conferida pelo SHA-256 antes de ser usada;
- **os repositórios da NVIDIA e da AMD no GitHub**, para DLSS, Streamline e FSR em versões
  fixas, quando você pede.

*Sistema*, *Procurar atualizações ao abrir* desliga a busca por atualizações.

## Compilar a partir do código

Windows 10/11 x64, Rust (a versão que o `rust-toolchain.toml` fixa), as ferramentas de build
C++ do MSVC, e o `dxc` (o que a variável `DXC` indicar, senão o mais novo dos Windows Kits), que
compila os shaders de substituição em `shaders/replace`.

```powershell
cargo build --release -p whiskey -p whiskey-launcher
cargo test -p whiskey-launcher -p whiskey-core
scripts\release.ps1    # dist\: o pacote e, com o NSIS instalado, o instalador
```

```
apps/whiskey      o programa da camada
apps/launcher     Whiskey.exe, o launcher: um app Win32 nativo desenhado por um canvas próprio
crates/whiskey-*  a camada: core, pe, loader, hle (as APIs do console), gpu (D3D12),
                  shader (o tradutor), formats, pipeline, game, tracy
shaders/replace   shaders de substituição
pipeline-lists    chaves de pipelines que vão no pacote (nada do jogo)
installer         o instalador NSIS
docs              como partes da camada funcionam
```

## Projeto

- **O trabalho acontece na `dev`.** Um merge na `main` que sobe a versão publica a versão
  sozinho, com a seção dela do [CHANGELOG.md](CHANGELOG.md) como notas.
- O [CONTRIBUTING.md](CONTRIBUTING.md) diz como ajudar, o [GOVERNANCE.md](GOVERNANCE.md) quem
  decide o quê, e o [AGENTS.md](AGENTS.md) o que agentes de IA devem seguir. Contribuições
  feitas com IA são bem-vindas quando dizem isso.
- [Issues](https://github.com/marquezinii/whiskey/issues/new/choose) para falhas, defeitos
  gráficos e cenas lentas; [Discussions](https://github.com/marquezinii/whiskey/discussions)
  para ideias, dúvidas e como uma versão roda no seu PC; [SECURITY.md](SECURITY.md) para o que
  ainda não deve ser público.

## Créditos e licença

O Whiskey se apoia no trabalho de outras pessoas: a camada vem do Yotikz, de yotikz_0, feito
sobre o larp, um [VIctory](https://github.com/Marvisak/VIctory) modificado, com correções do
VODKA, de forks do larp e de outros. O [CREDITS.md](CREDITS.md) nomeia todos, e o
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) os arquivos que o pacote leva e que não são do
Whiskey.

O Whiskey é software livre sob a **GNU General Public License, versão 3 ou posterior**. Veja a
[LICENSE](LICENSE).

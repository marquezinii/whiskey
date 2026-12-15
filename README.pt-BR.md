<p align="center">
  <img src=".github/assets/banner.png" alt="Whiskey" width="720">
</p>

<p align="center">
  <a href="https://github.com/marquezinii/whiskey/releases/latest"><b>Baixar</b></a>
  ·
  <a href="README.md">English</a>
  ·
  <a href="#para-pcs-mais-fracos">PCs mais fracos</a>
  ·
  <a href="CONTRIBUTING.md">Contribuir</a>
  ·
  <a href="CREDITS.md">Créditos</a>
</p>

O Whiskey roda um jogo de Xbox Series num PC com Windows, a partir da sua própria cópia do
jogo. É uma camada de compatibilidade com um launcher próprio, feito para ser confortável: um
instalador, um aplicativo nativo e leve em português e inglês, ajustes escolhidos para o seu
PC, o seu controle do jeito que ele é, e tudo mantido atualizado para você.

**Este repositório não contém arquivos, código ou conteúdo do jogo.** Você precisa da sua
própria cópia. O Whiskey não é afiliado nem endossado pela desenvolvedora ou publicadora do
jogo, nem por Microsoft, Sony, NVIDIA, AMD ou Intel.

<p align="center">
  <img src=".github/assets/launcher-home-pt.png" alt="O launcher do Whiskey" width="820">
</p>

## Instalação

1. Baixe o `Whiskey-Setup-<versão>.exe` do
   [último lançamento](https://github.com/marquezinii/whiskey/releases/latest) e execute. Não
   precisa de administrador. Escolha uma pasta num SSD com uns 10 GB livres para os caches.
2. Abra o Whiskey. Ele acha o seu jogo, lê o seu PC e escolhe uma predefinição, oferece baixar
   DLSS, Streamline e FSR dos repositórios da própria NVIDIA e AMD e, em placas NVIDIA, gravar
   o único ajuste de driver que o jogo precisa.
3. Clique em **JOGAR**.

A primeira abertura prepara os shaders do jogo antes de o menu responder, o que pode levar de
15 a 30 minutos; o progresso aparece no topo da tela. As próximas levam menos de um minuto.

Prefere sem instalador? O `whiskey-v<versão>-windows-x64.zip` do mesmo lançamento pode ser
extraído em qualquer lugar; abra o `Whiskey.exe`. Vindo de outro launcher? O Whiskey traz os
seus saves, e tudo de uma instalação anterior do Whiskey ou do Yotikz (opções, saves, caches).

O Windows pode avisar que não conhece o aplicativo: os arquivos não são assinados com um
certificado pago. Cada lançamento lista o SHA-256 dos arquivos para você conferir o download.

## O launcher

Um aplicativo nativo do Windows: sem navegador embutido, sem serviço em segundo plano, nada
rodando enquanto você joga além do jogo.

- **Início:** JOGAR, as opções rápidas embaixo dele (resolução, quadros, exibição,
  predefinição), quanto tempo você já jogou, e um cartão que diz o que este PC ainda precisa.
- **Gráficos:** predefinições para o seu PC (Leve, Equilibrado, Qualidade) a qualquer momento;
  resolução de saída, incluindo ultrawide; tela cheia ou janela; limite de quadros; VSync;
  limite para telas G-Sync e FreeSync; upscaler, modo e nitidez; geração de quadros; Reflex;
  modelo do DLSS; ray tracing; orçamento de texturas; nitidez das texturas e filtro
  anisotrópico; matemática dos shaders; prioridade do jogo; painel de desempenho.
- **Jogo:** vídeo de introdução, o que o launcher faz depois que o jogo abre, um atalho na
  área de trabalho que joga sem a janela (`Whiskey.exe --play`), a pasta do jogo,
  complementos que você tem, mouse e teclado com as teclas.
- **Controle:** os controles conectados agora, os símbolos que o jogo mostra (Xbox ou
  PlayStation), e os gatilhos adaptáveis do DualSense, a força deles, a resposta háptica e o
  touchpad.
- **Mods:** Kerosene, Menyoo DX12, Leonida Undead, Spotify Radio e SumoNoir Achievements
  instalados com um clique e atualizados pelo launcher, cada um direto dos lançamentos do
  autor; suas configurações ficam numa atualização. Uma chave joga sem eles.
- **Saves:** traga saves de outro launcher ou tudo de uma instalação anterior; faça backup com
  um clique.
- **Sistema:** a sua placa de vídeo e o driver, uma verificação da instalação, as bibliotecas,
  as versões do próprio Whiskey (atualizar, ou voltar para qualquer anterior), idioma, imagem
  de fundo, logs, caches.
- **Ajuda:** relatar um problema, a comunidade, e um pacote de suporte (seu log e opções num
  zip, sem o seu nome).

No jogo: **F10** abre os ajustes e **F9** o painel de desempenho.

## Controles

- **Controles de Xbox** funcionam direto, com a vibração dos gatilhos.
- **DualSense, DualSense Edge e DualShock 4** são lidos diretamente, por cabo ou Bluetooth,
  sem outro programa: os efeitos de gatilho do PS5 do próprio jogo nos gatilhos adaptáveis, a
  barra de luz, a vibração do PS5, resposta háptica nos atuadores do controle (por USB), o
  touchpad, e símbolos de PlayStation nos botões que o jogo mostra. Feche o Steam Input e o
  DS4Windows para o jogo, senão eles escondem o controle.
- **Mouse e teclado** jogam como um controle com mira 1:1; as teclas ficam no `bindings.ini`.

## Fluido, e leve no seu PC

- **Sem travada quando uma cena nova aparece:** os pipelines usados em cada sessão são
  lembrados e preparados enquanto o menu aparece; o pacote já traz as listas das sessões de
  teste, então a primeira abertura também ganha.
- **Memória sob controle:** em placas com menos de 10 GB o orçamento de texturas do jogo é
  ajustado para caber na placa, e a geração de quadros solta a memória quando desligada.
- **Placas AMD:** shaders feitos do jeito que o driver da AMD aceita; um pipeline em que o
  compilador do driver trava é deixado de fora na próxima abertura, que o launcher faz sozinho.
- **Toda parada de 250 ms ou mais é registrada com a causa** (linhas `hitch:` no
  `logs\play.log`), para o que sobrou ser achado e corrigido.
- **G-Sync e FreeSync:** a camada apresenta do jeito que uma tela de taxa variável precisa, e
  pode segurar os quadros logo abaixo da taxa da tela.

## Para PCs mais fracos

A predefinição **Leve** faz a maior parte disto para você. O que mais alivia mexendo menos na
imagem, testado numa RTX 4060 de 8 GB:

| Onde | Ajuste | O que faz |
| --- | --- | --- |
| Gráficos | Console: Series S | menos memória para tudo |
| Gráficos | Limite de quadros: 30 | a taxa do próprio jogo; mais estável que correr atrás de 60 |
| Gráficos | Resolução de saída: 1664x936 ou 1280x720 | menos trabalho para a placa, imagem mais suave |
| Gráficos | Orçamento de texturas: 2500 MB | mantém uma placa de 6 a 8 GB dentro do limite |
| Gráficos | Geração de quadros: desligada abaixo de 30 fps | abaixo disso, os quadros gerados borram e pesam no processador |
| Gráficos | Modo do upscaler: desempenho | ultra desempenho é ainda mais suave |
| Gráficos | Matemática rápida nos shaders: ligada | menos trabalho para a placa nas cenas mais pesadas |
| F10, Untested | Small object cull size: 2 (4 em processador lento) | objetos pequenos e distantes não são desenhados |
| F10, Untested | Particle shadows: off | quase não se nota |

Se o jogo está lento e a placa de vídeo longe do limite (painel do F9, ou `card about N% busy`
no `logs\play.log`), o limite é o processador: feche outros programas, mantenha o limite em 30
e a geração de quadros desligada, e experimente *Prioridade do jogo: Alta*.

## Requisitos

- Windows 10 ou 11, 64 bits.
- Processador com AVX2 (a maioria desde 2013); o launcher confere.
- Placa de vídeo DirectX 12 com 8 GB ou mais; o DLSS e a geração de quadros dele precisam de
  uma NVIDIA RTX (geração de quadros, RTX 40 ou 50), o FSR funciona em qualquer uma. Mantenha
  o driver atualizado: *Sistema* mostra a versão e onde baixar o mais novo.
- 16 GB de RAM. Feche outros programas enquanto joga: o jogo usa de 6 a 8 GB.
- A sua própria cópia do jogo.

## Ao lado do `Whiskey.exe`

| | |
| --- | --- |
| `options.ini` | com o que o launcher abre o jogo, cada opção explicada dentro dele |
| `bindings.ini` | as teclas de mouse e teclado |
| `logs\play.log` | o log da última sessão |
| `data\` | seus saves e os ajustes do jogo |
| `cache\` | shaders traduzidos, pipelines compilados e dados descomprimidos do jogo |
| `mods\` | os mods |

## Compilando

Windows 10/11 x64, Rust (a versão fixada em `rust-toolchain.toml`), as ferramentas de C++ do
MSVC e o `dxc` (o que `DXC` apontar, senão o mais novo dos Windows Kits), que compila os
shaders de substituição em `shaders/replace`.

```powershell
cargo build --release -p whiskey -p whiskey-launcher
cargo test -p whiskey-launcher -p whiskey-core
scripts\release.ps1    # dist\: o pacote e, com o NSIS instalado, o instalador
```

O trabalho acontece na branch `dev`; um merge na `main` que aumenta a versão publica o
lançamento sozinho. O [CONTRIBUTING.md](CONTRIBUTING.md) tem o resto, o [AGENTS.md](AGENTS.md)
o que agentes de IA devem seguir, e o [GOVERNANCE.md](GOVERNANCE.md) como o projeto é
conduzido. Contribuições feitas com IA são bem-vindas quando dizem que foram.

## Comunidade

- [Issues](https://github.com/marquezinii/whiskey/issues/new/choose) para travamentos,
  defeitos gráficos e cenas lentas. Pode escrever em português.
- [Discussões](https://github.com/marquezinii/whiskey/discussions) para ideias, dúvidas e como
  uma versão roda no seu PC.
- [SECURITY.md](SECURITY.md) para o que ainda não deve ser público.

## Créditos e licença

O Whiskey se apoia no trabalho de outras pessoas: a camada vem do Yotikz, de yotikz_0,
construído sobre o larp, um [VIctory](https://github.com/Marvisak/VIctory) modificado, com
partes do Darner, do VODKA e do larp. O [CREDITS.md](CREDITS.md) cita todos, e o
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) os arquivos do pacote que não são do Whiskey.

GPL-3.0-or-later. Veja [LICENSE](LICENSE).

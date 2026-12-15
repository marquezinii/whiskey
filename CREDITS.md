# Credits

Whiskey is free software built on the work of many people. This file names them; the licence
(GPL-3.0-or-later, [LICENSE](LICENSE)) is the same for every part.

## Where Whiskey comes from

Whiskey's source started as an import of **Yotikz** v2.7 (commit 4ae9808, 2026-12-13) by
**yotikz_0**: its layer as tuned for average PCs (the pipelines kept between starts and the lists
carried in the package, pipelines checked without translating their shaders, the automatic
texture budget, the interface at the screen's size, the AMD fixes, the log's hitch, card and
memory lines) and the first form of its launcher (finding the game, the settings for this PC,
the libraries' download, the transfer from an earlier install, the saves' import).

Yotikz's layer is built on **larp** (its commit 67a25de, 2026-12-05), itself a modified
[VIctory](https://github.com/Marvisak/VIctory) by Marvisak and its contributors. Thank you to
them, and to everyone larp names:

- **VIctory** by Marvisak and its contributors: the base of everything here.
- **[XCL](https://github.com/ivall/xcl)** by ivall and its contributors (GPL-2.0-only): a reference
  for how the same title behaves under another layer; fixes inspired by it were written anew.
- **[Darner](https://git.gtahub.st/TrustNo1/Darner)** by TrustNo1 and its contributors (GPL-3.0):
  the mouse and keyboard support (the bindings, the 1:1 look hook, the map and menu hooks) came
  from its v2026.12.04.01 release. Its contributors are listed below.

## What Whiskey brought from other projects

Each ported file says where it came from, at its top.

- **[VODKA](https://github.com/skuza-oss/vodka)** by skuza and its contributors (GPL-3.0): the
  PlayStation pads read straight from HID, the adaptive triggers, haptics, touchpad and the
  PlayStation button symbols (commit 926b76c), and the texture sharpness under an upscaler. Those
  files in turn credit VIscosity, VIctory-xmem (lobomfz), Darner and Linux's `hid-playstation`
  and `hid-sony` drivers, whose notes are kept in them. Also fixes and speed-ups from VODKA's
  releases and open pull requests by its contributors (the staging slots of exited threads, unset
  root views, the stream pager's count, the heaps' list, a pipeline's first bind, the fed heap's
  12-byte views, the shader cache on a full disk, the final gather at 4K, the pieces' free runs,
  the relay, and others); each commit names its origin. Also comforts from its open pull
  requests, written anew: prompts a held key no longer pulls back (2680), the watchdog fed while
  no frame begins (2983), the cursor hidden while a pad is played (2743), the vibration that
  follows the device in use (2767), A/B and X/Y swapped (2733) and the eased stick (2812), other
  hosts' pipeline sets let go of (2607), and the note on Defender's exclusions (3017). Also the
  design of the XMA decoder's lead, hold and refill and of the Opus and convolution work on
  threads of their own (VODKA at
  commit 926b76c; the latter from LarpCity #3858 and #5132), the heaps of 4 MiB for ray tracing's and
  geometry's chunks (pull request 2457 by Arkenoz, and LarpCity #5692 as VODKA carries it) and
  the DLSS feature let go before its replacement is made (pull request 1666), and the back
  buffers' block sized for a 4K output as well, so a Series S at 4K starts (commit 926b76c).
- **[Beer-by-Foxhound](https://github.com/readmet3xt-lab/Beer-by-Foxhound)** by readmet3xt-lab
  (GPL-3.0), through VODKA: DXGI's Alt+Enter turned off on every factory, and undone.
- **[DarlingLucia](https://github.com/Praisser/DarlingLucia)** by Praisser and its contributors
  (GPL-3.0): the placed buffers' heaps that try to grow again after running out of memory
  (commit ffa230a, written there with Claude), the pool of the lists' constants buffers on the
  card (pull request 17) and the allocator's smallest-memory strategy for the streamed
  textures' heaps (commit b9bae8e).
- **[larp-amd](https://github.com/iceboerg00/larp-amd)** by iceboerg00 and its contributors
  (GPL-3.0): ideas written anew here: a sample that is not a number kept out of the reverb
  (#1258), the XMA context's fields written with a compare-exchange (#1399, from VODKA's
  issue 416), the placed copies' budget taken in one step (TibixDev's commit b53f699), and
  the waking of those who wait for the upload memory and the exact buffer of a close's
  upload (#1404 and #1400, the first from LarpCity #6855).
- **[larp](https://github.com/larpcity/larp)** by larpcity and its contributors (GPL-3.0): the
  recording threads' priority and the per-thread cache of the tracked cells; the game saves'
  recovery and checks, the async calls' race fixes, the title memory's fixes and its low 4 GiB
  cushion, the BC7 dictionary reading of BCPack (there from cool_fox), the recording threads'
  all-or-nothing install, the audio mix's lock, the view finish job's guard, the range
  allocator's lock (there from Victory-xmem, by vMohammad24), the larger alias pool, the in-place
  monitorx/mwaitx and insertq patches, and the mip reads dropped with their queue.

- **The wet weathers' rain**, written anew from ideas, no code taken (the addresses and the
  instruction bytes it checks for the game's build are facts from Palmline's and VODKA's tables,
  LarpCity's and sov87's in turn): KetcappDev's
  [Larp Universal Rain Fix](https://github.com/KetcappDev/Larp-Universal-Rain-Fix) (MIT), as
  Enlil's rain fix and VODKA's `rain.rs` (kGierek's pull request 2326, GPL-3.0-or-later) carry it:
  the game's own rainy presets for the wet weather types and the falling rain's intensity set
  while they rain. The account of what holds the game's weather, and of why it stays stuck, is
  that of [sov87/larp-weather-fix](https://github.com/sov87/larp-weather-fix)
  (GPL-3.0-or-later) and of LarpCity's weather fix (lowbit, FIocker, boludoz, maxdoorman), which
  VODKA, larp-amd, Palmline and clancy carry; their changes to the schedule were not taken.

## What Whiskey adds

Its own launcher (the window drawn whole, the pages, English and Brazilian Portuguese, presets
at any time, the game's picture settings, launch options, the pads' page, the mods, the saves'
backup, the versions and the self-update, the support bundle), the installer and the release
workflow, VSync, the cap for G-Sync and FreeSync screens, forced anisotropic filtering, and the
project's documents. The history of this repository has each change.

## Darner's contributors

Darner's repository was restarted with a single first commit on 2026-12-01. Its code is the work of
everyone below, who wrote the commits of the history before that. Thank you.

The graphics-heap twin, the 256-byte constant buffers and the conditional flag stores come from a
contributor's performance fork (the "scarlett" branch, 2026-12-02).

The name Darner was suggested by [u/Virtual_Spare_3037](https://www.reddit.com/user/Virtual_Spare_3037/).

- 0x4e454f
- 0xkn0wh3r3
- 101Leafy
- 1mosce
- 73N1X
- 9hvn9yt2vk-netizen
- a
- Abdellah K.
- abilliontokens
- Abolfazl Montazer
- ACSchafer
- adam
- Adamit0
- adelmosabba
- adhd-speed
- Advait Palve
- adwen-007
- Afutuga
- AgneyaK
- Ahyildiz
- aidanthehorrible
- AlanQiang0418
- ALeCs1080
- alessiodeia
- Alex Pogorov
- Alilou92
- Alxspb
- Andrea Casale
- Andrew Song
- andrewpozdnakov7-jpg
- Andreww2009
- AnoHunted
- armin
- ArnoX5
- artor410
- ashrafsdrop
- AsterionXeity
- aventureroestelar-source
- AwkGrep256
- Aws
- Babu Akhil
- BackseatDrivers-Unbound
- BaggyALPHA
- ballsimulation
- banaanpapa
- Barbital11111
- BastienRdz
- BE29ZZ
- bigboss22869
- Bionov
- Biskwit
- BlackBookOfficial
- Blitzball996
- Bloxive
- Bora Sevim
- borntofrag
- Brazzo978
- broccolize
- brucegrapes
- Bruno Magalhães
- Burak Bayraktaroglu
- burgmarcos
- bvtterbroot
- cadfan
- cafeoh
- Caillou
- Calvix2k
- Cannnabis
- cansevenhalim0-ui
- Capt-Speed
- Carlos Sant'Anna
- cccw
- CDworks-Design
- chaseb64
- Chris James
- Claude
- cnuonr
- codec_d
- Coder629nx
- Codex
- Codex Assistant
- compaccount1-coder
- cosminn1337
- CowboyBingus
- CristianCiubancan
- Cuon7
- CuteBooty
- cwWwWwW
- cxccxc
- cxchhh
- CyberCroissant
- Czer0xx
- Damokles2
- danielibabet
- Darner contributor
- Darner performance research
- darner-4060
- darner-contributor
- Darnerwillbeours222
- Dathinel
- David Palacios
- Davide
- dcastell1
- Demos974
- Denkiyaa
- DenseCow
- derkoch1337
- Devin
- DexNom
- dheerajc8073
- Diego
- Diego Casares
- DiosET3RN0
- ditugapt
- divyeshganta
- DocBlack89
- Dominik Fuchs
- DoubleD17
- dsh38
- duckey-dev
- DueTonight
- Duff
- DuskyProjects
- dys
- dyshay
- EatCodeSleep2
- Eduardo Bertozzi
- Eduardo Oliveira
- egehan9129
- eipastel
- Electricrocks
- ElectroBroskie
- Elijah Rosen
- elsi06
- Enzo Souza Duarte
- erax4193
- Erwan Leboucher
- Escarribur
- EspressU
- Ethan Anderson
- Exorion
- FaLLenSkiLL
- Fama Roman
- fever308
- FIocker
- flav
- Fleurrenza
- fluffyflattershy-afk
- fox-5090
- fromrivertothesea
- fuzeofficial
- fxceless
- g25367329-alt
- Gabriele Cabrini
- GANESH.G R
- Gauss999
- Gaussian
- gertvw23
- ghptc
- Gilles
- gilmar-sales
- gilmarcs
- Giuseppe Rainone
- GraVI
- grosterr
- HailLucifer666
- Hamody47YT
- Harnoor Singh
- harrisotiropoulos-jpg
- hatch
- henriazz10
- Henrique Bueno
- heresfilly09
- Hermes Agent
- heromike405-arch
- hingeowl
- holoslicer
- hophaver
- HQasper
- hussainmussa
- iBooM72
- icdmkg2
- ifBars
- igoroliveiradevv
- illuminatedfellow
- imjustprism
- Indy2l
- invismann
- IRennie74
- IridiumLotus
- iridiumlotus
- IronMan
- isgti07-hub
- ismailchaka1
- ItsMK1
- itsRevela
- Jake
- James
- JARVIX
- jaschinski97-ops
- JCreecher
- Jeremy Goldberg
- Jeremy Ruiz
- Jesper-Andersson
- jhon17parizotto-byte
- Jineggegg
- JoeY54
- joeypercia
- John
- Jonathan
- Jose
- JRamos1993
- JuanF007
- julio
- justrealyme
- k0ma
- Kajcsi
- kc01-8
- KelvinSilvaDev
- Kenzi
- Keshav Bihani
- kewb
- Kikoarl
- kkrlock
- KoLolX3
- kp
- krofty
- Kyle Soderlund
- L-696
- lameloball2813-ui
- LaunchDoesntCode
- ldanyyl
- Leonardo Capitani Pansonato
- LF2000 Builder
- Local engineering
- Local Test
- lordon1a
- Louis Faust
- Luca121
- LucaruluDev
- Lucas Caldeira
- LUIS LARIOS
- Luiz Gustavo Benicio Neves
- Luiz Neves
- Luiz Otavio Mello de Campos
- Lyrnc
- M4gnif1cus
- Maledetto
- Manley.B
- Manuel Pérez
- Maraco91
- marquezini
- marquezlale-creator
- Marvis
- masteraapjes
- Mateo
- Mateus Biegalski
- Matheus
- mattiolocoding
- mdrzn
- MeckeDev
- Mehmet Can Özcan
- Melow-code
- meower
- Mericas77
- mgunes1311-lab
- Michael Strassburger
- Mikael Järvinen
- mikan123pro
- mikey
- mint17
- Mit1123
- mizzied
- MMaddoux
- moe-miau
- MrSquirrel489
- mstrmoos
- Mumogg
- Murillo Jorge Nóbrega de Melo
- nathanbzrr
- Nazzgy
- NemesisDawn
- Nick Bell
- nidea1
- nino-exe
- Nixitov
- noahp
- Noelmo Melo
- Noname0202
- Nosheboo
- Nostyxx
- NotADonky43
- NotGomenesai
- notquiteog
- NuraadGit
- nyxctura
- oddiums
- OGShotz
- Omeya Sawant
- Ondra97
- openragee
- P2GR
- Paul Hachmang
- Pedro Castro
- Pedro Fortunato
- pes7
- Peter Großmann
- pgm1207
- pharos-off
- Pierrespeick
- Pietro
- popsterrs
- Pototoooo
- psttt432454
- PsyloZ
- qlfu
- qramiq
- quaternion
- r4.
- Rafa7046
- raffclar
- RanoGames
- Rayane Daoudi
- RB-404
- readmet3xt-lab
- regiumlepidi
- Remag501
- remijn
- Richard
- Robbie Groenewoudt
- robzombie91
- RVZO6
- Sadounet01
- Saitken91
- saltdam36
- sansj24k
- Santiago Quiceno Puerta
- Saul5662
- sdelectron
- seabed-dev
- Sebastian
- Sebastian Kondratowicz
- ShalakZ
- sharan104
- Shawn
- shreezzz
- shym_v
- simbaui4life
- Sinan Mutlu
- SkivHisink
- sklzygit
- SlopComp
- slyde
- SmallDevBigNothing
- smolpupperino
- spacede
- spk
- spook40
- Starchaser1024
- Stas Darevskiy
- steven-seagull27
- superboynick
- superhero-520
- Surendher R
- T1bolus
- t90
- tedin7
- Tex
- TG0000
- tharun-37
- thatb1end
- thatblend
- The-DarkMatter
- Theconesfm
- TheDarkDnKTv
- theOleksiyHoncharov
- TheOriginalF
- ThePerfomance
- thesubtleties
- Thomas Askharoun
- Tigran Zhampeissov
- tikD1337
- timorjay
- Togicx
- Tolko
- Travis Johnson
- tribbedev
- Trillazill
- Tristan1019-user
- trustno1-code
- trustno1-coder
- tupacfan04
- txmazing
- tyr0nsur
- uiliannn
- unueberlegt
- upipibi
- usehoplite[bot]
- Vanthys
- Vax
- VI Personal
- vilanxVI
- vilaris
- viper-community
- VIREX
- Vladimir
- Vladislav
- vvzxcvv
- Vyacheslav Venglovsky
- Walid ben miled
- Walking Sim Game
- warmooff-ops
- Wazzabeee
- whoalin1
- wike1701
- Wiktorxd-1
- wish131400
- wrq2007
- wzl271
- Xiaobonor
- xiepeixuan
- xrobau
- xss3009
- xteral67
- Yaekai
- yanggx98
- yeedgrthfgv
- Yorivel
- Yoruiopz
- Yoshi-233
- YounesAH15
- Your Name
- Your Name Here
- Yuanzer
- yujqitm
- Yumaste
- Yusuf Al-Khawaldeh
- Yve
- ZazaJr24
- ZBZD-p
- zicrwang
- 李雨峰
- 王锐琪
- 给伊莉雅补魔
- 蜃晞芒

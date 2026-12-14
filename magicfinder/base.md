# magicfinder/base — a branch única do motor

Desde 14/12/2026 o build do motor mescla UMA branch nossa, `magicfinder/base`, sobre a tag do
phase-rs que está em `magicfinder/tag-pin.txt`. As 259 branches `card/*` e `ai/*` que existiam
viraram essa branch (integração da v0.125.0 com as datas fixas) e não são mais mescladas uma a uma.

## Por que

De 15/11 a 14/12 o pino ficou em v0.125.0. A v0.126.0 conflitava em código com 13 branches, o
porte não tinha dono e as rotinas seguiram criando branch sobre a tag velha. Com uma tag nova do
upstream por dia, a distância só crescia (v0.145.0 conflitava com 186 das 257 branches). Com uma
branch só, cada tag nova conflita no máximo uma vez, e o conflito se resolve onde ele aparece.

## Regras

- `magicfinder/base` já tem a tag do pino mesclada. **O pino e a base andam juntos**: a tag do
  `tag-pin.txt` é sempre a última mesclada na base. Pino vazio faria o `plan` pegar a tag mais nova
  e mesclar por cima da base, e o conflito pararia o build.
- `branches.json` começa por `{"branch":"magicfinder/base"}`. Branch nova (relatos, cobertura) sai
  de `origin/magicfinder/base` e entra no FIM da lista.
- Subir a base para a tag seguinte: `git merge vX.Y.0` na base, resolver, `cargo check` dos quatro
  crates, suíte do engine e da IA, push da base, e no mesmo PR do `magicfinder-ci` o pino novo.
  Quando o upstream absorveu uma correção nossa, fica a versão dele; a nossa só onde cobre mais.
- De vez em quando, dobrar as branches da lista para dentro da base (merge na base, tirar as
  linhas) mantém a lista curta.

- `magicfinder/base-branches.json` lista as branches que viraram a base (para conferir se uma
  correção antiga está no build).

## v0.127.0 → v0.145.0 (14/12/2026)

A base recebeu as 19 tags de uma vez, uma de cada vez (`git merge vX.Y.0` por tag), e a suíte inteira
dos quatro crates passou no topo. O que mudou de lado:

- **Cedido ao upstream** (ele passou a ler a carta, e a nossa produção saiu): Kíli (equipar grátis),
  Gift of Perfection, Lord of the Nazgûl, Thundermane, Mission Briefing, Choco, Mardu Siegebreaker,
  Borg Queen, Starfall Invocation, Canopy Cover, Drakuseth, Plumb, Grimoire of the Dead, Dragon's Fire,
  Kytheon, Typhoid Mary, Mistcaller/Hallowed Moonlight.
- **Mantido do fork** (lê mais, e certo; testes do upstream adaptados com nota "Fork:"): proteção
  contra subtipo, Persecute/Crosis, Oath of Nissa, Fiendslayer Paladin, Karsus Depthguard (`~'s power`),
  Zurgo, Harmless Offering, Death's Approach, Case of the Uneaten Feast (só "cast"; Kethis segue lacuna).
- **Corrigido no topo** (a v0.145 deixava calado o errado): Moonlight Bargain (o "resto" lia o exílio e
  não movia nada), Kraven (varredura em massa), Sleep e Wings of Hubris, Feed the Cycle, Desecration
  Demon (recusa narrada), Q, Golgari Signet ao lado de terreno incolor, Vexing Shusher, Hostility.
- **Lacuna honesta reaberta na fila**: Cabal Therapy, Cabal Therapist, Gyome, Crypsis, Devoted Caretaker.
- Dobradas na base junto com a v0.145: `card/mf-relatos-20261214-14` (Welding Jar) e
  `card/mf-cobertura-20261214-16` (Pippin; Gix).
- **Perdido**: o memo de alvos da mesa gigante (`ai/bigboard-target-offers`) não sobreviveu à reescrita
  da caminhada de alvos do upstream; medir a mesa gigante de novo antes de recolocar.

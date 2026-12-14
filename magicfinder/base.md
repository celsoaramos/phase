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

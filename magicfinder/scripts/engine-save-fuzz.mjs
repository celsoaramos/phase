/**
 * Joga partidas IA × IA com precons de Commander e, a cada passo, salva e restaura o estado:
 * é o que o Desfazer, o recarregar e a volta de uma queda fazem. Estado que o motor
 * exporta e depois recusa vira uma linha com a espera e a mensagem (telemetria
 * `settle_error`: "undo: Failed to deserialize GameState: …").
 *
 *   node magicfinder/scripts/engine-save-fuzz.mjs --base <prefixo do build> \
 *     --decks ../magic/public/precons/decks/ --out <dir> --seconds 60 --from 0 [--diff easy] [--every]
 *
 * Um processo por execução (o WASM é singleton): para ir mais rápido, rode vários com
 * `--from` diferente. O estado recusado fica em `<dir>/<deck>-<passo>.json`.
 */
import fs from 'node:fs'
import path from 'node:path'
import { createNodeEngine, seat } from './lib/phaseEngineNode.mjs'

const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i >= 0 ? process.argv[i + 1] : d }
const out = arg('out', '/tmp/save-fuzz')
const until = Date.now() + Number(arg('seconds', '60')) * 1000
const difficulty = arg('diff', 'easy')
/** Restaurar custa ~0,3 s; por padrão só os estados com uma resolução suspensa (os que já falharam). */
const every = process.argv.includes('--every')
const base = arg('base', undefined)
fs.mkdirSync(out, { recursive: true })

const COMMANDER = {
  format: 'Commander', starting_life: 40, min_players: 2, max_players: 6,
  deck_size: { type: 'Exactly', data: 100 }, singleton: true, command_zone: true,
  commander_damage_threshold: 21, range_of_influence: null, team_based: false,
  uses_commander: true, supplies_fixed_deck: false, sideboard_policy: { type: 'Forbidden' },
  default_deck_copy_limit: { type: 'UpTo', data: 1 }, allow_debug_actions: false,
}
const dir = new URL(`file://${path.resolve(arg('decks', '../magic/public/precons/decks'))}/`)
const files = fs.readdirSync(dir).sort()
const load = (i) => {
  const d = JSON.parse(fs.readFileSync(new URL(files[((i % files.length) + files.length) % files.length], dir), 'utf8'))
  return { id: d.id, seat: seat(d.cards.map(c => [c.name, c.quantity]), d.commander) }
}

const { call, version } = await createNodeEngine(base ? { base } : {})
const seen = new Map()
let games = 0, steps = 0
for (let g = Number(arg('from', '0')); Date.now() < until; g++) {
  const a = load(g), b = load(g * 7 + 31)
  try {
    await call('initializeGame', { deckData: { player: a.seat, opponent: b.seat, ai_decks: [], ai_difficulties: [] }, seed: g + 1, formatConfig: COMMANDER, matchConfig: { match_type: 'Bo1' }, playerCount: 2, firstPlayer: g % 2 })
  } catch (e) { console.log(`${a.id} × ${b.id}: não começou (${String(e.message).slice(0, 160)})`); continue }
  games++
  let last = ''
  for (let step = 0; step < 3000 && Date.now() < until; step++) {
    const json = await call('exportState')
    const st = JSON.parse(json), s = st.state ?? st, w = s.waiting_for
    if (w.type === 'GameOver') break
    if (every || s.resolving_stack_entry || s.resolving_stack_outcome || (s.resolution_stack?.length ?? 0) > 0) { steps++; try { await call('restoreState', { stateJson: json }) } catch (e) {
      const msg = String(e.message).slice(0, 200), key = `${msg} | ${w.type}`
      seen.set(key, (seen.get(key) ?? 0) + 1)
      // Recusa já vista: não repete no log, e a partida segue (o motor guarda o estado de antes).
      if (seen.get(key) === 1) {
      const file = path.join(out, `${a.id}-${b.id}-${step}.json`)
      fs.writeFileSync(file, json)
      const entry = s.resolving_stack_entry
      console.log(`✗ T${s.turn_number} ${s.phase} ${w.type} · ${msg}\n   resolvendo: ${entry ? (s.objects[entry.source_id]?.name ?? '?') : '—'} · última: ${last}\n   ${file}`)
      }
    } }
    const who = w.data?.player ?? w.data?.pending?.[0]?.player ?? s.priority_player
    let action = null
    try {
      const p = await call('getAiActionProposal', { difficulty, playerId: who })
      if (p) { await call('submitAiActionProposal', { proposal: p }); action = p.action }
    } catch (e) { if (/NOT_INITIALIZED|unreachable|panicked/.test(String(e.message))) { console.log(`fatal ${a.id} × ${b.id}: ${String(e.message).slice(0, 200)}`); process.exit(3) } }
    if (!action) {
      const la = await call('getLegalActionsForViewer', { viewerId: who }).catch(() => null)
      action = (la?.actions ?? []).find(x => x.type === 'PassPriority') ?? la?.actions?.[0]
      if (!action) break
      try { await call('submitAction', { actor: who, action }) } catch { break }
    }
    const id = action.data?.object_id ?? action.data?.source_id
    last = `${action.type}${id != null ? ` ${s.objects[id]?.name ?? id}` : ''}`
  }
}
console.log(`\n${version}: ${games} partidas, ${steps} passos salvos e restaurados`)
for (const [k, n] of seen) console.log(`  ${n}× ${k}`)
process.exit(0)

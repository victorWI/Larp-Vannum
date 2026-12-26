import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8')

test('the Video memory page uses the engine model\'s texture savings', () => {
  const model = JSON.parse(read('../src/vram-model.json'))
  const source = read('../src/vannum/goals.ts')
  const copy = source.match(/const model = \{ split: (\d+), texture_one: \[(\d+), (\d+)\], texture_two: \[(\d+), (\d+)\] \}/)
  assert.ok(copy, 'goals.ts keeps its copy of the figures')
  assert.deepEqual(copy.slice(1).map(Number), [model.split, ...model.texture_one, ...model.texture_two])
})

test('page change counts sit on their own line and never break', () => {
  const css = read('../src/vannum/goals.css')
  const rule = css.match(/\.goal-nav \.goal-state b \{([^}]*)\}/)
  assert.ok(rule)
  assert.match(rule[1], /display:\s*block/)
  assert.match(rule[1], /white-space:\s*nowrap/)
})

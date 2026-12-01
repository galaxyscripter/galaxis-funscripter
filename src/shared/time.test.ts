import { expect, it } from 'vitest'
import { milliseconds } from './time'

it('reads a time however it is written', () => {
  expect(['460ms', '.46s', ' 0.46s', '1s', '', '0s'].map(milliseconds)).toEqual([460, 460, 460, 1000, 0, 0])
})

import { createSlice, type PayloadAction } from '@reduxjs/toolkit';

import type { RootState } from './store';

export const selectCount = (state: RootState) => state.counter.value;

export default counterSlice.reducer;

const counterSlice = createSlice({
  name: 'counter',
  initialState,
  reducers: {
    increment(state) {
      state.value += 1;
    },
    add(state, action: PayloadAction<number>) {
      state.value += clamp(action.payload);
    },
  },
});

export const { increment, add } = counterSlice.actions;

const initialState: CounterState = { value: 0 };

function clamp(n: number) {
  return Math.min(n, 100);
}

interface CounterState {
  value: number;
}

import { all, call, put, takeLatest } from 'redux-saga/effects';

import { api } from '../api';

export default function* rootSaga() {
  yield all([watchOrders()]);
}

function* watchOrders() {
  yield takeLatest('orders/fetch', fetchOrders);
}

function* fetchOrders(action) {
  const orders = yield call(api.getOrders, action.payload);
  yield put({ type: 'orders/loaded', orders: normalise(orders) });
}

const normalise = (orders) => orders.map((o) => ({ ...o, id: String(o.id) }));

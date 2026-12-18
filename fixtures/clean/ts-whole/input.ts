// Order helpers.
import { api } from '@/api';
import { unusedHelper } from './helpers'; // left over from a refactor
// eslint-disable-next-line import/no-cycle
import { cycleThing } from './cycle';
import lodash from 'lodash';

import { Unused } from './unused';

export const load = (id: string) => api.get(`/orders/${id}`);

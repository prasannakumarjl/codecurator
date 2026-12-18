'use client';
// @ts-nocheck – header pragma must stay first
import React, { useState } from 'react';

import { useQuery } from '@tanstack/react-query';
// navigation helpers
import { useNavigation } from '@react-navigation/native'; // v7

import { Button } from '@/components/Button';

import { formatPrice } from '../utils/format';
import type { CartItem, Order } from '../types';
import type Schema from './schema';
import type { Field } from './schema';
import * as api from '../api';
import { fetchCart } from '../api';

import styles from './Cart.styles';

import logo from '../assets/logo.png';
import 'react-native-gesture-handler';
import { View } from 'react-native';

import { z } from 'zod';
// curator-ignore: must load before theme
import { registerFonts } from './fonts';
import { theme, colors } from '@/theme';

export function Cart() {
  return <View />;
}

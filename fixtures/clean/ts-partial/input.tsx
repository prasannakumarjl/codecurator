import React, { useEffect, useMemo, useState } from 'react';
import { View, Text as RNText, StyleSheet, type ViewStyle, type TextStyle } from 'react-native';
import {
  formatPrice,
  formatDate,
  parseDate,
} from '@/lib/format';
import Logo, * as Assets from '../assets';
import type { Order, Customer } from './types';
import './polyfills';

type Props = { order: Order; style?: ViewStyle };

export function OrderRow({ order, style }: Props) {
  const [open, setOpen] = useState(false);
  useEffect(() => setOpen(false), [order.id]);
  return (
    <View style={[styles.row, style]}>
      <Logo />
      <RNText>{formatPrice(order.total)}</RNText>
      <RNText>{formatDate(order.createdAt)}</RNText>
    </View>
  );
}

const styles = StyleSheet.create({ row: { padding: 8 } });

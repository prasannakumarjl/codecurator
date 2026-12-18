import {StyleSheet} from 'react-native';
import {colors} from '../theme/colors';
import {spacing as space} from '../theme/spacing';

// Card layout; keep in sync with the list row.
export const styles = StyleSheet.create({
  card: {
    padding: space.md,
    backgroundColor: colors.white,
  },
  header: {
    flexDirection: 'row',
  },
  title: {
    fontSize: 16,
  },
  row: {
    flexDirection: 'row',
    justifyContent: 'space-between',
  },
});

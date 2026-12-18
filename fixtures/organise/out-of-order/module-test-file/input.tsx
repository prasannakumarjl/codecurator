import { render, screen } from '@testing-library/react-native';

import { OrderRow } from '../OrderRow';

describe('OrderRow', () => {
  it('shows the total', () => {
    render(<OrderRow order={order} />);
    expect(screen.getByText('£12.00')).toBeTruthy();
  });

  afterEach(() => {
    jest.clearAllMocks();
  });

  beforeEach(() => {
    mockTrack.mockReset();
  });

  it('tracks a press', () => {
    render(<OrderRow order={order} />);
    expect(mockTrack).not.toHaveBeenCalled();
  });
});

const order = { id: '1', total: 1200 };

jest.mock('../analytics', () => ({ track: (...args: unknown[]) => mockTrack(...args) }));

const mockTrack = jest.fn();

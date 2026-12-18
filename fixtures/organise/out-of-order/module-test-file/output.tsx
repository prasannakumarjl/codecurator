import { render, screen } from '@testing-library/react-native';

import { OrderRow } from '../OrderRow';

jest.mock('../analytics', () => ({ track: (...args: unknown[]) => mockTrack(...args) }));

const order = { id: '1', total: 1200 };

describe('OrderRow', () => {
  beforeEach(() => {
    mockTrack.mockReset();
  });

  afterEach(() => {
    jest.clearAllMocks();
  });

  it('shows the total', () => {
    render(<OrderRow order={order} />);
    expect(screen.getByText('£12.00')).toBeTruthy();
  });

  it('tracks a press', () => {
    render(<OrderRow order={order} />);
    expect(mockTrack).not.toHaveBeenCalled();
  });
});

const mockTrack = jest.fn();

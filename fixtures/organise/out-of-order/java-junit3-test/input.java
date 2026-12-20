package shop.legacy;

import junit.framework.TestCase;

public class PriceTest extends TestCase {
    public void testRounds() {
        assertEquals("1.10", format(1.1));
    }

    private String format(double d) {
        return Price.format(d);
    }

    protected void tearDown() {
        Price.reset();
    }

    public void testZero() {
        assertEquals("0.00", format(0));
    }

    protected void setUp() {
        Price.locale("en");
    }
}

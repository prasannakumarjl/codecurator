package shop.legacy;

import junit.framework.TestCase;

public class PriceTest extends TestCase {
    protected void setUp() {
        Price.locale("en");
    }

    protected void tearDown() {
        Price.reset();
    }

    public void testRounds() {
        assertEquals("1.10", format(1.1));
    }

    public void testZero() {
        assertEquals("0.00", format(0));
    }

    private String format(double d) {
        return Price.format(d);
    }
}

package shop.app;

import org.testng.annotations.AfterMethod;
import org.testng.annotations.AfterSuite;
import org.testng.annotations.BeforeClass;
import org.testng.annotations.BeforeMethod;
import org.testng.annotations.BeforeSuite;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

public class LoginTest extends BaseTest {
    private LoginPage loginPage;
    private HomePage homePage;

    @BeforeSuite
    public void startDriver() {
        driver = Drivers.start();
    }

    @BeforeClass
    public void pages() {
        loginPage = new LoginPage(driver);
        homePage = new HomePage(driver);
    }

    @BeforeMethod
    public void openApp() {
        driver.launchApp();
    }

    @AfterMethod(alwaysRun = true)
    public void closeApp() {
        driver.closeApp();
    }

    @AfterSuite
    public void stopDriver() {
        driver.quit();
    }

    @Test(priority = 2, dataProvider = "users")
    public void logsIn(String user, String pass) {
        loginPage.login(user, pass);
        Assert.assertTrue(homePage.isLoaded());
    }

    @Test(priority = 1)
    public void showsLogin() {
        Assert.assertTrue(loginPage.isLoaded());
    }

    @DataProvider(name = "users")
    public Object[][] users() {
        return new Object[][] {{"anna", "secret"}};
    }
}

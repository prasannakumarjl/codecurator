package shop.app;

import org.testng.annotations.AfterMethod;
import org.testng.annotations.AfterSuite;
import org.testng.annotations.BeforeClass;
import org.testng.annotations.BeforeMethod;
import org.testng.annotations.BeforeSuite;
import org.testng.annotations.DataProvider;
import org.testng.annotations.Test;

public class LoginTest extends BaseTest {
    @Test(priority = 2, dataProvider = "users")
    public void logsIn(String user, String pass) {
        loginPage.login(user, pass);
        Assert.assertTrue(homePage.isLoaded());
    }

    @AfterSuite
    public void stopDriver() {
        driver.quit();
    }

    @DataProvider(name = "users")
    public Object[][] users() {
        return new Object[][] {{"anna", "secret"}};
    }

    @BeforeMethod
    public void openApp() {
        driver.launchApp();
    }

    @Test(priority = 1)
    public void showsLogin() {
        Assert.assertTrue(loginPage.isLoaded());
    }

    @BeforeClass
    public void pages() {
        loginPage = new LoginPage(driver);
        homePage = new HomePage(driver);
    }

    @AfterMethod(alwaysRun = true)
    public void closeApp() {
        driver.closeApp();
    }

    @BeforeSuite
    public void startDriver() {
        driver = Drivers.start();
    }

    private LoginPage loginPage;
    private HomePage homePage;
}

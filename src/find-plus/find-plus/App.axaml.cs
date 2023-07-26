using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using find_plus.Controls;
using find_plus.ViewModels;
using find_plus.Views;
using Splat;
using System.Globalization;

namespace find_plus
{
    public partial class App : Application
    {
        public App()
        {

            Locator.CurrentMutable.RegisterLazySingleton(() => new ApplicationContext(), typeof(IApplicationContext));


        }
        public override void Initialize()
        {

            AvaloniaXamlLoader.Load(this);
            Manager.Instance.Init();

        }
        public override void RegisterServices()
        {
            base.RegisterServices();

           //AvaloniaBlazorWebViewBuilder.Initialize(default, setting =>
           //{
           //    //this is setting for blazor 
           //    setting.ComponentType = typeof(findplus.Shared.App);
           //    setting.Selector = "#app";

           //    //because avalonia support the html css and js for resource ,so you must set the ResourceAssembly 
           //    //setting.IsAvaloniaResource = true;
           //    setting.ResourceAssembly = typeof(findplus.Shared.App).Assembly;
           //}, inject =>
           //{ //you can inject the resource in this
           //    inject.AddMasaBlazor(builder =>
           //    {
           //        builder.ConfigureTheme(theme =>
           //        {
           //            theme.Themes.Light.Primary = "#4318FF";
           //            theme.Themes.Light.Accent = "#4318FF";
           //        });
           //    }).AddI18nForServer("wwwroot/i18n");
           //    inject.AddGlobalForServer();
           //    //you can inject the resource in this
           //    //inject.AddSingleton<WeatherForecastService>();
           //});
        }

        public override void OnFrameworkInitializationCompleted()
        {
            Assets.Localization.Resources.Culture = new CultureInfo("zh-CN");

            if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
            {
                desktop.MainWindow = new MainWindow
                {
                    DataContext = new MainViewModel()
                };
            }
            else if (ApplicationLifetime is ISingleViewApplicationLifetime singleViewPlatform)
            {
                singleViewPlatform.MainView = new MainView
                {
                    DataContext = new MainViewModel()
                };
            }

            base.OnFrameworkInitializationCompleted();
        }
    }
}
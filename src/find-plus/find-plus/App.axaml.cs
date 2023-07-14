using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using find_plus.ViewModels;
using find_plus.ViewModels.Navigate;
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
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common;
using find_plus.Desktop.ViewModels;
using find_plus.Desktop.Views;
using find_plus.Desktop.Views.Navi;
using find_plus.Search;
using find_plus.Search.Searchs;
using Microsoft.Extensions.DependencyInjection;
using Syncfusion.SfSkinManager;
using Syncfusion.Themes.Windows11Light.WPF;
using Syncfusion.Windows.Shared;
using System;
using System.Collections.Generic;
using System.Configuration;
using System.Data;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;

namespace find_plus.Desktop
{
	/// <summary>
	/// Interaction logic for App.xaml
	/// </summary>
	public partial class App : Application
	{
        public App()
        {
			SfSkinManager.ApplyStylesOnApplication = true;

			Syncfusion.Licensing.SyncfusionLicenseProvider.RegisterLicense("MjYyNjk1OEAzMjMyMmUzMDJlMzBZL1Z4Ui9TUlhvYUptQTNIU1Mzck1vNHExSWNpUTR1VzZlWUhyZDFTYk1jPQ==");
			Services = ConfigureServices();
			CurrentService.Instance.Services = Services;
		}

		protected override void OnStartup(StartupEventArgs e)
		{
			base.OnStartup(e);
		}

		/// <summary>
		/// Gets the current <see cref="App"/> instance in use
		/// </summary>
		public new static App Current => (App)Application.Current;

		/// <summary>
		/// Gets the <see cref="IServiceProvider"/> instance to resolve application services.
		/// </summary>
		public IServiceProvider Services { get; }

		/// <summary>
		/// Configures the services for the application.
		/// </summary>
		private static IServiceProvider ConfigureServices()
		{
			

			var services = new ServiceCollection();
			services.AddSingleton<MainViewModel>();
			services.AddSingleton<FileTreeViewModel>();
			services.AddSingleton<TabViewModel>();
			services.AddSingleton<OpenFolderView>();
			services.AddSingleton<SearchViewModel>();

			services.AddSingleton<DirecotryTree>();
			services.AddSingleton<SearchView>();

			services.AddSingleton<SearchManager>();
			services.AddSingleton<SearchFactory>();
			services.AddSingleton<SearchQueueManage>();

			services.AddTransient<TextSearch>();
			services.AddTransient<PdfSearch>();
			services.AddTransient<DocSearch>();


			return services.BuildServiceProvider();
		}
	}
}

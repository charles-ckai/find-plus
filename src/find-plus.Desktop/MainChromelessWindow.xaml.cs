using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Documents;
using System.Windows.Forms;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Navigation;
using System.Windows.Shapes;
using find_plus.Desktop.Common.Extension;
using find_plus.Desktop.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Win32;

using Syncfusion.SfSkinManager;
using Syncfusion.Windows.Shared;

namespace find_plus.Desktop
{
	/// <summary>
	/// Interaction logic for MainChromelessWindow.xaml
	/// </summary>
	public partial class MainChromelessWindow : ChromelessWindow
	{

		private MainViewModel viewModel;
		public MainChromelessWindow()
		{

			InitializeComponent();

			System.Threading.Thread.CurrentThread.CurrentUICulture = new System.Globalization.CultureInfo("zh-CN");
			MainViewModel.NavigationService = navigateFrame.NavigationService;

			viewModel = App.Current.Services.GetRequiredService<MainViewModel>();
			App.Current.Services.GetRequiredService<FileTreeViewModel>();
			this.DataContext = viewModel;
		}

		private void MenuItemAdv_Click(object sender, RoutedEventArgs e)
		{

			viewModel.CurrentDirPath = FileTreeExtension.OpenFolder();

		}
	}
}

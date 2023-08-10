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
			SfSkinManager.SetTheme(this, new Theme("Windows11Light") { ScrollBarMode = ScrollBarMode.Compact  });

			InitializeComponent();

			System.Threading.Thread.CurrentThread.CurrentUICulture = new System.Globalization.CultureInfo("zh-CN");
			MainViewModel.NavigationService = navigateFrame.NavigationService;

			viewModel = App.Current.Services.GetRequiredService<MainViewModel>();
			this.DataContext= viewModel;
		}

		private void MenuItemAdv_Click(object sender, RoutedEventArgs e)
		{
			var folderBrowserDialog = new FolderBrowserDialog();
			folderBrowserDialog.ShowNewFolderButton = false;
			folderBrowserDialog.RootFolder = Environment.SpecialFolder.Personal;
			var result=folderBrowserDialog.ShowDialog();

			
			if (result== System.Windows.Forms.DialogResult.OK)
			{
				viewModel.CurrentDirPath = folderBrowserDialog.SelectedPath;
			}
			

		}
    }
}

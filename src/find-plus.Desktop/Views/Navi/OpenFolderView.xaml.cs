using find_plus.Desktop.Common.Extension;
using find_plus.Desktop.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Navigation;
using System.Windows.Shapes;

namespace find_plus.Desktop.Views.Navi
{
	/// <summary>
	/// OpenFolderView.xaml 的交互逻辑
	/// </summary>
	public partial class OpenFolderView : BaseView
	{
		public OpenFolderView()
		{
			InitializeComponent();
		}

		private void Button_Click(object sender, RoutedEventArgs e)
		{
			var viewModel = App.Current.Services.GetRequiredService<MainViewModel>();

			viewModel.CurrentDirPath = FileTreeExtension.OpenFolder();

			MainViewModel.NavigationService.Navigate(App.Current.Services.GetRequiredService<DirecotryTree>());
		}
	}
}

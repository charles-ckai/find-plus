using CommunityToolkit.Mvvm.Messaging;
using find_plus.Desktop.Message;
using find_plus.Desktop.Models;
using find_plus.Desktop.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.VisualBasic.ApplicationServices;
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

namespace find_plus.Desktop.Views
{
	/// <summary>
	/// DirecotryTree.xaml 的交互逻辑
	/// </summary>
	public partial class DirecotryTree : UserControl
	{

		
		public DirecotryTree()
		{
			InitializeComponent();
			DataContext = App.Current.Services.GetRequiredService<FileTreeViewModel>();
			fileTree.ItemDoubleTapped += FileTree_ItemDoubleTapped;
		}

		private void FileTree_ItemDoubleTapped(object? sender, Syncfusion.UI.Xaml.TreeView.ItemDoubleTappedEventArgs e)
		{
			if(e.Node.Content is FileTreeItem treeItem)
			{
				WeakReferenceMessenger.Default.Send(new AddTabItem(treeItem));
			}
		}
	}
}

using CommunityToolkit.Mvvm.Messaging;
using find_plus.Common.Models;
using find_plus.Desktop.Message;
using find_plus.Desktop.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Windows.Controls;

namespace find_plus.Desktop.Views
{
	/// <summary>
	/// DirecotryTree.xaml 的交互逻辑
	/// </summary>
	public partial class DirecotryTree : BaseView
	{

		
		public DirecotryTree()
		{
			InitializeComponent();
			DataContext = App.Current.Services.GetRequiredService<FileTreeViewModel>();
		}

		private void FileTree_ItemDoubleTapped(object? sender, Syncfusion.UI.Xaml.TreeView.ItemDoubleTappedEventArgs e)
		{
			
			if (e.Node.HasChildNodes)
			{
				e.Node.IsExpanded = !e.Node.IsExpanded;
				return;
			}
			if (e.Node.Content is FileTreeItem treeItem)
			{
				WeakReferenceMessenger.Default.Send(new AddTabItem(treeItem));
			}
		}
	}
}

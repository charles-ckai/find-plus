using Avalonia;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using Avalonia.ReactiveUI;
using find_plus.Models.Navigates;
using find_plus.ViewModels.Navigate;
using ReactiveUI;

namespace find_plus.Views.NavigateViews;

public partial class FileTreeView : ReactiveUserControl<FileTreeViewModel>
{
    public FileTreeView()
    {
		this.WhenActivated(disposables => {

			var fileTree=this.FindControl<TreeView>("fileTree");

		
			fileTree.DoubleTapped += FileTree_DoubleTapped;
			//this.Bind(ViewModel,p=>p.NavigateIcons,o=>o.NaviList.Resources).DisposeWith(disposables);
		});
		AvaloniaXamlLoader.Load(this);
	}

	private void FileTree_DoubleTapped(object? sender, Avalonia.Input.TappedEventArgs e)
	{
		if(sender is TreeView treeView)
		{
			var node = treeView.SelectedItem as Node;
			if (node != null&&node.IsLeaf)
			{
				MessageBus.Current.SendMessage<Node>(node, "FileTreeOpen");
			}
			

		}
		
	}
}
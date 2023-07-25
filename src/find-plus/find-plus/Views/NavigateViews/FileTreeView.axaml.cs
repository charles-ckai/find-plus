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
        this.WhenActivated(disposables =>
        {

            var fileTree = this.FindControl<TreeView>("fileTree");


#pragma warning disable CS8602 // 解引用可能出现空引用。
            fileTree.DoubleTapped += FileTree_DoubleTapped;
#pragma warning restore CS8602 // 解引用可能出现空引用。
            //this.Bind(ViewModel,p=>p.NavigateIcons,o=>o.NaviList.Resources).DisposeWith(disposables);
        });
        AvaloniaXamlLoader.Load(this);
    }

    private void FileTree_DoubleTapped(object? sender, Avalonia.Input.TappedEventArgs e)
    {
        if (sender is TreeView treeView)
        {
            var node = treeView.SelectedItem as Node;
            if (node != null && node.IsLeaf)
            {
                MessageBus.Current.SendMessage<Node>(node, "FileTreeOpen");
            }


        }

    }
}
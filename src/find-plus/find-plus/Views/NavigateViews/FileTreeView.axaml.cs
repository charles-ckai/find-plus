using Avalonia;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using Avalonia.ReactiveUI;
using find_plus.ViewModels.Navigate;
using ReactiveUI;

namespace find_plus.Views.NavigateViews;

public partial class FileTreeView : ReactiveUserControl<FileTreeViewModel>
{
    public FileTreeView()
    {
		this.WhenActivated(disposables => {
			//this.Bind(ViewModel,p=>p.NavigateIcons,o=>o.NaviList.Resources).DisposeWith(disposables);
		});
		AvaloniaXamlLoader.Load(this);
	}
}
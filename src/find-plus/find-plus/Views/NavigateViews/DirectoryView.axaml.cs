using Avalonia.Markup.Xaml;
using Avalonia.ReactiveUI;
using find_plus.ViewModels.Navigate;
using ReactiveUI;

namespace find_plus.Views.NavigateViews;

public partial class DirectoryView : ReactiveUserControl<DirectoryViewModel>
{
    public DirectoryView()
    {

        this.WhenActivated(disposables =>
        {

            //this.OneWayBind(ViewModel,(x=>x.RouterControl),o=>o.DirectoryRouter).DisposeWith(disposables);
        });
        AvaloniaXamlLoader.Load(this);
    }
}
using Avalonia.Controls;
using find_plus.ViewModels.Navigate;
using find_plus.Views.NavigateViews;
using ReactiveUI;
using Splat;
using System;

namespace find_plus
{
    public class AppViewLocator : IViewLocator
    {
        public IViewFor? ResolveView<T>(T? viewModel, string? contract = null)
        {
            return viewModel switch
            {
                DirectoryViewModel context => GetView<DirectoryView>(context),
                SearchViewModel context => GetView<SearchView>(context),
                OpenFolderViewModel context => new OpenFolderView() { DataContext = context },
                FileTreeViewModel context => GetView<FileTreeView>(context),

                _ => throw new ArgumentOutOfRangeException(nameof(viewModel))
            };
        }

        public T GetView<T>(ReactiveObject context) where T : UserControl, new()
        {
            var viewObject = Locator.Current.GetService<T>();
            if (viewObject == null)
            {
                Locator.CurrentMutable.RegisterLazySingleton(() => new T() { DataContext = context }, typeof(T));
                viewObject = Locator.Current.GetService<T>();
            }
#pragma warning disable CS8603 // 可能返回 null 引用。
            return viewObject;
#pragma warning restore CS8603 // 可能返回 null 引用。
        }
    }
}

using Avalonia.Platform.Storage;
using find_plus.Views;
using ReactiveUI;
using Splat;
using System;
using System.Linq;
using System.Reactive;

namespace find_plus.ViewModels.Navigate
{
    public class OpenFolderViewModel : ReactiveObject, IRoutableViewModel
    {
        public IScreen HostScreen { get; }
        public string? UrlPathSegment => Guid.NewGuid().ToString().Substring(0, 5);
        private IApplicationContext _context;
        public OpenFolderViewModel(IScreen screen)
        {
            HostScreen = screen;
            _context = Locator.Current.GetService<IApplicationContext>()!;
            OpenDirectoryCommand = ReactiveCommand.CreateFromTask(async () =>
            {


                var result = await MainWindow.Instance.StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions() { AllowMultiple = false });
                if (result == null || result.Count <= 0) return;
                _context.CurrentDirectoyPath = result.First().Path.AbsolutePath;


                MessageBus.Current.SendMessage(_context, "currentDirectoryPathChanged");



            });
        }
        public ReactiveCommand<Unit, Unit> OpenDirectoryCommand { get; }


    }
}

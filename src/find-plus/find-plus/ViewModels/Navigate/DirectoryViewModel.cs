using Avalonia.Controls;
using Avalonia.Platform.Storage;
using find_plus.Views;
using ReactiveUI;
using Splat;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reactive;
using System.Text;
using System.Threading.Tasks;
namespace find_plus.ViewModels.Navigate
{
	public class DirectoryViewModel : ReactiveObject, IRoutableViewModel, IScreen
	{
		public RoutingState Router { get; } = new RoutingState();

		public IScreen HostScreen { get; }
		public string? UrlPathSegment => Guid.NewGuid().ToString().Substring(0, 5);


		public Avalonia.ReactiveUI.RoutedViewHost RouterControl  { get; set; }
		

		public DirectoryViewModel(IScreen screen)
		{
			HostScreen = screen;

			
			
			
			//MessageBus.Current.Listen<IApplicationContext>("currentDirectoryPathChanged").InvokeCommand(CurrentDirectoryPathChangedCommand);
		}

	}
}

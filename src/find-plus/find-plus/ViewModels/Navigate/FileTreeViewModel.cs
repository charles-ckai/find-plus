using DynamicData;
using find_plus.Models.Navigates;
using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Reactive;
using System.Text;
using System.Threading.Tasks;
using static System.Net.Mime.MediaTypeNames;

namespace find_plus.ViewModels.Navigate
{
	public class FileTreeViewModel : ReactiveObject, IRoutableViewModel
	{
		public IScreen HostScreen { get; }
		public string? UrlPathSegment => Guid.NewGuid().ToString().Substring(0, 5);


		public string CurrentDiretoryPath { get; set; }


		public ObservableCollection<Node> Items { get; set; }
		public ObservableCollection<Node> SelectedItems { get; set; }

		public FileTreeViewModel(IScreen screen, string diretoryPath)
		{
			CurrentDiretoryPath = diretoryPath;
			HostScreen = screen;
			if (!string.IsNullOrWhiteSpace(CurrentDiretoryPath) && Directory.Exists(CurrentDiretoryPath))
			{
				UpdateFileTree();
			}
			CurrentDirectoryPathChangedCommand = ReactiveCommand.Create<IApplicationContext>((param) =>
			{
				CurrentDiretoryPath = param.CurrentDirectoyPath;
				UpdateFileTree();
			});
			MessageBus.Current.Listen<IApplicationContext>("currentDirectoryPathChanged").InvokeCommand(CurrentDirectoryPathChangedCommand);
		}


		private void UpdateFileTree()
		{
			Items = new ObservableCollection<Node>();

			Node rootNode = new Node(CurrentDiretoryPath);
			rootNode.Subs = GetSubfolders(CurrentDiretoryPath);

			Items.Add(rootNode);
		}

		//private ObservableCollection<Node> GetSubFolderAndFiles(string strPath)
		//{
		//	ObservableCollection<Node> subFiles = new ObservableCollection<Node>();

		//	DirectoryInfo root = new DirectoryInfo(strPath);
		//	foreach (FileInfo f in root.GetFiles())
		//	{
		//		subFiles.Add(new Node(f.FullName, true));
		//	}
		//	return subFiles;
		//}
		private ObservableCollection<Node> GetSubFiles(string strPath)
		{
			ObservableCollection<Node> subFiles = new ObservableCollection<Node>();

			DirectoryInfo root = new DirectoryInfo(strPath);
			foreach (FileInfo f in root.GetFiles())
			{
				subFiles.Add(new Node(f.FullName, true));
			}
			return subFiles;
		}
		private ObservableCollection<Node> GetSubfolders(string strPath)
		{
			ObservableCollection<Node> subfolders = new ObservableCollection<Node>();
			string[] subdirs = Directory.GetDirectories(strPath, "*", SearchOption.TopDirectoryOnly);

			foreach (string dir in subdirs)
			{
				Node thisnode = new Node(dir);

				if (Directory.GetDirectories(dir, "*", SearchOption.TopDirectoryOnly).Length > 0)
				{
					thisnode.Subs = new ObservableCollection<Node>();

					thisnode.Subs = GetSubfolders(dir);
				}
				else
				{
					var subFiles= GetSubFiles(dir);
					if (thisnode.Subs != null)
						thisnode.Subs.AddRange(subFiles);
					else
						thisnode.Subs = subFiles;
				}

				subfolders.Add(thisnode);
			}

			return subfolders;
		}
		public ReactiveCommand<IApplicationContext, Unit> CurrentDirectoryPathChangedCommand { get; set; }

	}
}

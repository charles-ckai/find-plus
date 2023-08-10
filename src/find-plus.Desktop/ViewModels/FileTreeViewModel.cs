using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Desktop.Message;
using find_plus.Desktop.Models;
using Syncfusion.Linq;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.ViewModels
{
	public partial class FileTreeViewModel : ObservableObject, IRecipient<CurrentPathChanged>
	{
		private ObservableCollection<FileTreeItem> items;

		public ObservableCollection<FileTreeItem> Items
		{
			get => items;
			set => SetProperty(ref items, value);
		}
        public FileTreeViewModel()
        {
			WeakReferenceMessenger.Default.Register<CurrentPathChanged>(this);

		}
		[ObservableProperty]
		private string currentPath;

		public void Receive(CurrentPathChanged message)
		{
			CurrentPath = message.Value;
			Items = GetSubfolders(message.Value);
		}
		private ObservableCollection<FileTreeItem> GetSubFiles(string strPath)
		{
			ObservableCollection<FileTreeItem> subFiles = new ObservableCollection<FileTreeItem>();

			DirectoryInfo root = new DirectoryInfo(strPath);
			foreach (FileInfo f in root.GetFiles())
			{
				subFiles.Add(new FileTreeItem(f.FullName, true));
			}
			return subFiles;
		}
		private ObservableCollection<FileTreeItem> GetSubfolders(string strPath)
		{
			ObservableCollection<FileTreeItem> subfolders = new ObservableCollection<FileTreeItem>();
			string[] subdirs = Directory.GetDirectories(strPath, "*", SearchOption.TopDirectoryOnly);

			foreach (string dir in subdirs)
			{
				FileTreeItem thisnode = new FileTreeItem(dir);

				if (Directory.GetDirectories(dir, "*", SearchOption.TopDirectoryOnly).Length > 0)
				{
					thisnode.Children = new ObservableCollection<FileTreeItem>();

					thisnode.Children = GetSubfolders(dir);
				}
				else
				{
					var subFiles = GetSubFiles(dir);
					if (thisnode.Children != null)
					{
						subFiles.ForEach(x =>
						{
							thisnode.Children.Add(x);
						});
					}

					else
						thisnode.Children = subFiles;
				}
				subfolders.Add(thisnode);

			}
			var files = GetSubFiles(strPath);
			if (subfolders != null)
			{
				files.ForEach(x =>
				{
					subfolders.Add(x);
				});
			}
			else
				subfolders = files;

			return subfolders;
		}
	}
}

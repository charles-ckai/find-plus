using find_plus.Common.Models;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Extention
{
	public class FileTreeExtension
	{
		public static ObservableCollection<FileTreeItem> GetSubFiles(string strPath)
		{
			ObservableCollection<FileTreeItem> subFiles = new ObservableCollection<FileTreeItem>();

			DirectoryInfo root = new DirectoryInfo(strPath);
			foreach (FileInfo f in root.GetFiles())
			{
				subFiles.Add(new FileTreeItem(f.FullName, true));
			}
			return subFiles;
		}
		public static ObservableCollection<FileTreeItem> GetSubfolders(string strPath)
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
						foreach (FileTreeItem child in subFiles)
						{
							thisnode.Children.Add(child);
						}
						
					}

					else
						thisnode.Children = subFiles;
				}
				subfolders.Add(thisnode);

			}
			var files = GetSubFiles(strPath);
			if (subfolders != null)
			{
				foreach (FileTreeItem child in files)
				{
					subfolders.Add(child);
				}

			
			}
			else
				subfolders = files;

			return subfolders;
		}


		
	}
}

using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Xml.Linq;

namespace find_plus.Common.Folder
{
	public class FolderExtentions
	{

		public static List<Node> GetCurrentDirAndFile(string strPath, bool hasParent = false)
		{
			List<Node> subfolders = new List<Node>();
			string[] subdirs = Directory.GetDirectories(strPath, "*", SearchOption.TopDirectoryOnly);
			if (subdirs.Length > 0)
			{
				foreach (string dir in subdirs)
				{
					var node = new Node(dir);
					if(hasParent)
						node.PPath=strPath;
					subfolders.Add(node);

				}


			}
			var files = GetSubFiles(strPath,  hasParent);
			if (subfolders != null)
				subfolders.AddRange(files);
			else
				subfolders = files;

			return subfolders;
		}

		private static List<Node> GetSubFiles(string strPath,bool hasParent = false)
		{
			List<Node> subFiles = new List<Node>();

			DirectoryInfo root = new DirectoryInfo(strPath);
			foreach (FileInfo f in root.GetFiles())
			{
				var node = new Node(f.FullName, true);
				if (hasParent)
					node.PPath = strPath;
				subFiles.Add(node);
			}
			return subFiles;
		}
		//public static ObservableCollection<Node> GetSubfolders(string strPath)
		//{
		//	ObservableCollection<Node> subfolders = new ObservableCollection<Node>();
		//	string[] subdirs = Directory.GetDirectories(strPath, "*", SearchOption.TopDirectoryOnly);

		//	foreach (string dir in subdirs)
		//	{
		//		Node thisnode = new Node(dir);

		//		if (Directory.GetDirectories(dir, "*", SearchOption.TopDirectoryOnly).Length > 0)
		//		{
		//			thisnode.Subs = new ObservableCollection<Node>();

		//			thisnode.Subs = GetSubfolders(dir);
		//		}
		//		else
		//		{
		//			var subFiles = GetSubFiles(dir);
		//			if (thisnode.Subs != null)
		//				thisnode.Subs = new ObservableCollection<Node>(thisnode.Subs.Concat(subFiles));
		//			else
		//				thisnode.Subs = subFiles;
		//		}
		//		subfolders.Add(thisnode);

		//	}
		//	var files = GetSubFiles(strPath);
		//	if (subfolders != null)
		//		subfolders = new ObservableCollection<Node>(subfolders.Concat(files));
		//	else
		//		subfolders = files;

		//	return subfolders;
		//}

		//public static Node FindNode(ObservableCollection<Node> nodes, string strPath)
		//{
		//	foreach (var item in nodes)
		//	{
		//		if(item.FullPath==strPath)
		//			return item;
		//		if (item.Subs?.Count > 0)
		//		{
		//			var node= FindNode(item.Subs, strPath);
		//			if (node != null) return node;
		//		}
		//	}
		//	return null;
		//}
	}
}

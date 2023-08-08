using CommunityToolkit.Mvvm.ComponentModel;
using System.Collections.ObjectModel;
using System.IO;

namespace find_plus.Common.Folder
{
    public class Node
    {
        public List<Node> Subs { get; set; }

        public bool Expanded { get; set; }

		public string NodeText { get; set; }
		public string FullPath { get; set; }

		public bool IsLeaf { get; set; }

        public bool HasChild { get; set; }

		public string PPath { get; set; }

		public Node(string _strFullPath, bool isLeaf = false)
        {
            FullPath = _strFullPath;
            NodeText = Path.GetFileName(_strFullPath);
            IsLeaf = isLeaf;
            HasChild = !isLeaf;

		}
    }
}

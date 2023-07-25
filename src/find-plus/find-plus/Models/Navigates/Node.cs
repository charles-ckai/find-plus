using System.Collections.ObjectModel;
using System.IO;

namespace find_plus.Models.Navigates
{
    public class Node
    {
        public ObservableCollection<Node> Subs { get; set; }

        public string NodeText { get; }
        public string FullPath { get; }

        public bool IsLeaf { get; set; }

#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        public Node(string _strFullPath, bool isLeaf = false)
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        {
            FullPath = _strFullPath;
            NodeText = Path.GetFileName(_strFullPath);
            IsLeaf = isLeaf;
        }
    }
}

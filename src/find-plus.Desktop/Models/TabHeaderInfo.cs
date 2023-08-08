
using CommunityToolkit.Mvvm.ComponentModel;
using System.Collections.ObjectModel;

namespace find_plus.Desktop.Models
{
    public class TabHeaderInfo : ObservableObject
    {
        /// <summary>
        /// 标题
        /// </summary>
        public string Title { get; set; }
        /// <summary>
        /// 图标
        /// </summary>
        public string Icon { get; set; }

        /// <summary>
        /// 路径
        /// </summary>
        public string Path { get; set; }

    }
}

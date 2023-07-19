using Avalonia.Controls;
using find_plus.Models.Contents;
using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.ViewModels.Content
{
	public class TabViewModel:ReactiveObject
	{
        public TabViewModel()
        {
			Tabs = new ObservableCollection<TabItemInfo>() { 
			new TabItemInfo() { Header =new TabHeaderInfo{  Icon="Search",Title="sss.txt"}, },
			new TabItemInfo() {Header =new TabHeaderInfo{  Icon="Search",Title="sss234.docx"}},
			new TabItemInfo() { Header =new TabHeaderInfo{  Icon="Search",Title="sss.txt"}, },
			new TabItemInfo() {Header =new TabHeaderInfo{  Icon="Search",Title="sss234.docx"}},new TabItemInfo() { Header =new TabHeaderInfo{  Icon="Search",Title="sss.txt"}, },
			new TabItemInfo() {Header =new TabHeaderInfo{  Icon="Search",Title="sss234.docx"}},
			new TabItemInfo() { Header =new TabHeaderInfo{  Icon="Search",Title="sss.txt"}, },
			new TabItemInfo() {Header =new TabHeaderInfo{  Icon="Search",Title="sss234.docx"}},
			new TabItemInfo() { Header =new TabHeaderInfo{  Icon="Search",Title="sss.txt"}, },
			new TabItemInfo() {Header =new TabHeaderInfo{  Icon="Search",Title="sss234.docx"}},
			new TabItemInfo() { Header =new TabHeaderInfo{  Icon="Search",Title="sss.txt"}, },
			new TabItemInfo() {Header =new TabHeaderInfo{  Icon="Search",Title="sss234.docx"}}
			};

		}
        public ObservableCollection<TabItemInfo> Tabs { get; set; }
    }
}
